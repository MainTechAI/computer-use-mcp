"""Use AT-SPI actions on a uniquely identified X11 window. No global input."""
import json
import os
import subprocess
import sys
from collections import Counter, deque

try:
    import pyatspi as at
except ImportError:
    sys.exit("Install python3-pyatspi and enable desktop accessibility for background control.")


def target_window(window):
    pid, title = window["pid"], window["title"]
    xid = str(int(window["id"], 0))
    owner = subprocess.check_output(["xdotool", "getwindowpid", xid], text=True)
    if int(owner) != pid or not title:
        sys.exit("Window owner or title changed. Inspect again.")
    if os.path.basename(os.readlink(f"/proc/{pid}/exe")) != window["processName"]:
        sys.exit("Window process changed. Inspect again.")
    # AT-SPI does not guarantee XID attributes. Reject ambiguous top-level
    # windows in both lists, including ones hidden by a different workspace.
    lines = subprocess.check_output(["wmctrl", "-lp"], text=True).splitlines()
    ids = [int(cols[0], 0) for line in lines if len(cols := line.split(None, 4)) == 5
           and cols[2] == str(pid) and cols[4] == title]
    if ids != [int(xid)]:
        sys.exit("Cannot identify a unique X11 window by PID and title.")
    matches = []
    for app in at.Registry.getDesktop(0):
        if app and app.get_process_id() == pid:
            matches.extend(w for w in app if w and w.name == title)
    if len(matches) != 1 or matches[0].getState().contains(at.STATE_ICONIFIED):
        sys.exit("No unique visible AT-SPI window. Check desktop accessibility.")
    return matches[0]


def toggle_state(state):
    if state.contains(at.STATE_INDETERMINATE):
        return "Indeterminate"
    return "On" if state.contains(at.STATE_CHECKED) else "Off"


def run(req):
    window, action = req["window"], req["action"]
    queue = deque([(target_window(window), "0")])
    controls, truncated, visited = [], False, 0
    query = req.get("query", "").strip().lower()
    roles = {role.strip().lower() for role in req.get("roles", []) if role.strip()}
    offset, limit = req.get("offset", 0), req.get("maxControls", 250)
    total = matched = 0
    available = Counter()
    while queue:
        el, path = queue.popleft()
        visited += 1
        if not el or el.getRole() == at.ROLE_PASSWORD_TEXT or el.get_process_id() != window["pid"]:
            continue
        state = el.getState()
        if state.contains(at.STATE_DEFUNCT):
            if req.get("requireComplete"):
                truncated = True
            continue
        depth = path.count(".")
        descend = action != "tree" or depth < req.get("maxDepth", 6)
        if not descend and req.get("requireComplete") and el.childCount:
            truncated = True
        for i in range(el.childCount if descend else 0):
            if visited + len(queue) >= 2500:
                truncated = True
                break
            queue.append((el[i], f"{path}.{i}"))
        if action == "tree":
            offscreen = not (state.contains(at.STATE_SHOWING) and state.contains(at.STATE_VISIBLE))
            if offscreen and not req.get("includeOffscreen"):
                continue
            role, name = el.getRoleName(), el.name or ""
            if roles and role.lower() not in roles:
                continue
            if query and query not in name.lower() and query not in role.lower():
                continue
            try:
                rect = el.queryComponent().getExtents(at.DESKTOP_COORDS)
            except NotImplementedError:
                continue
            if rect.width <= 0 or rect.height <= 0:
                continue
            if len(controls) >= req.get("maxElements", 150):
                truncated = True
                break
            controls.append(dict(ref=len(controls)+1, depth=depth, role=role, name=name,
                                 isEnabled=state.contains(at.STATE_ENABLED), isOffscreen=offscreen,
                                 bounds=dict(x=rect.x, y=rect.y, width=rect.width, height=rect.height),
                                 center=dict(x=rect.x + rect.width//2, y=rect.y + rect.height//2)))
            if el.getRole() in (at.ROLE_CHECK_BOX, at.ROLE_TOGGLE_BUTTON, at.ROLE_CHECK_MENU_ITEM):
                controls[-1]["toggleState"] = toggle_state(state)
            if state.contains(at.STATE_EDITABLE):
                try:
                    field = el.queryText()
                    count = field.characterCount
                    controls[-1]["value"] = field.getText(0, min(160, count))
                    if count > 160:
                        controls[-1]["valueTruncated"] = True
                except NotImplementedError:
                    pass
            continue
        if not all(state.contains(s) for s in (at.STATE_ENABLED, at.STATE_SHOWING, at.STATE_VISIBLE)):
            continue
        actions = []
        try:
            iface = el.queryAction()
            index = next((i for i in range(iface.nActions)
                          if iface.getName(i).lower() in ("click", "press", "activate", "toggle")), None)
            if index is not None:
                actions.append("toggle" if el.getRole() == at.ROLE_CHECK_BOX else "invoke")
        except NotImplementedError:
            pass
        if state.contains(at.STATE_EDITABLE):
            try:
                editable = el.queryEditableText()
                actions.append("setValue")
            except NotImplementedError:
                pass
        if not actions:
            continue
        role, name = el.getRoleName(), el.name or ""
        key = json.dumps([path, role, name, el.get_attributes()])
        if action == "inspect":
            item = dict(key=key, role=role, name=name, actions=actions)
            if "toggle" in actions:
                item["value"] = toggle_state(state)
            if "setValue" in actions:
                field = el.queryText()
                item["value"] = field.getText(0, min(160, field.characterCount))
            total += 1
            available[role] += 1
            if roles and role.lower() not in roles:
                continue
            if query and not any(query in s.lower() for s in (name, role, item.get("value", ""))):
                continue
            matched += 1
            if offset < matched <= offset + limit:
                controls.append(item)
        elif key == req["key"] and action in actions:
            ok = editable.setTextContents(req["text"]) if action == "setValue" else iface.doAction(index)
            if not ok:
                sys.exit("AT-SPI action refused. Inspect before retrying.")
            return {"dispatched": True}
    if action == "tree":
        return {"window": window, "elements": controls, "truncated": truncated}
    if action != "inspect":
        sys.exit("Stale or unavailable AT-SPI control. Inspect again.")
    return {"controls": controls, "truncated": truncated,
            "totalControls": total, "matchedControls": matched, "availableRoles": available}


try:
    print(json.dumps(run(json.load(sys.stdin))))
except Exception as error:
    import traceback
    line = traceback.extract_tb(error.__traceback__)[-1].lineno
    sys.exit(f"AT-SPI background request failed ({type(error).__name__}, line {line}). Check permissions and inspect again.")
