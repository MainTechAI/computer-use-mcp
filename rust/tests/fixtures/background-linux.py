"""Run in a disposable X11 session under dbus-run-session and Xvfb."""
import json
import os
import subprocess
import sys
import time

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk


def fixture():
    window = Gtk.Window(title="T3 background fixture")
    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
    window.add(box)
    field, button, check = Gtk.Entry(), Gtk.Button(label="Apply"), Gtk.CheckButton(label="Option")
    password = Gtk.Entry()
    password.set_visibility(False)
    password.get_accessible().set_name("Protected")
    field.get_accessible().set_name("Input")
    for widget in (field, button, check, password):
        box.add(widget)
    button.connect("clicked", lambda b: b.set_label(
        "Passed" if check.get_active() and field.get_text() == "T3 ✓" else "Failed"))
    window.show_all()
    other = Gtk.Window(title="Foreground")
    other.show_all()
    other.present()
    Gtk.main()


def run(pid):
    for _ in range(50):
        rows = subprocess.check_output(["wmctrl", "-lp"], text=True).splitlines()
        matches = [line.split()[0] for line in rows if line.endswith("T3 background fixture")]
        if matches:
            break
        time.sleep(0.1)
    window = dict(id=matches[0], pid=pid, title="T3 background fixture",
                  processName=os.path.basename(os.readlink(f"/proc/{pid}/exe")))

    def call(action="inspect", **kwargs):
        request = dict(window=window, action=action, **kwargs)
        return json.loads(subprocess.check_output([sys.executable, "native/linux/background.py"],
                                                   input=json.dumps(request), text=True, timeout=15))

    def state():
        return tuple(subprocess.check_output(["xdotool", cmd]) for cmd in ("getactivewindow", "getmouselocation"))

    time.sleep(1)
    before = state()
    assert int(before[0]) != int(window["id"], 0)
    controls = call()["controls"]
    assert all(c["name"] != "Protected" for c in controls)
    page = call(offset=1, maxControls=1)
    assert page["controls"] == controls[1:2]
    assert page["matchedControls"] == len(controls)
    assert [c["name"] for c in call(query="apply")["controls"]] == ["Apply"]
    tree = call("tree")
    assert not any(el["name"] == "Protected" for el in tree["elements"])
    assert any(el["name"] == "Apply" and el["isEnabled"] for el in tree["elements"])
    assert any(el["name"] == "Option" and el.get("toggleState") == "Off" for el in tree["elements"])
    assert any(el["name"] == "Input" and el.get("value") == "" for el in tree["elements"])
    for name, action in [("Input", "setValue"), ("Option", "toggle"), ("Apply", "invoke")]:
        target = next((c for c in controls if c["name"] == name), None)
        assert target and action in target["actions"], controls
        assert call(action, key=target["key"], text="T3 ✓")["dispatched"]
        assert state() == before
    final = call()["controls"]
    assert any(c["name"] == "Passed" for c in final), final
    final_tree = call("tree", requireComplete=True)
    assert not final_tree["truncated"]
    assert not any(el["name"] == "Apply" for el in final_tree["elements"])
    assert any(el["name"] == "Option" and el.get("toggleState") == "On" for el in final_tree["elements"])
    assert any(el["name"] == "Input" and el.get("value") == "T3 ✓" for el in final_tree["elements"])
    assert any(el["name"] == "Passed" for el in call("tree", query="passed")["elements"])


if __name__ == "__main__":
    if "fixture" in sys.argv:
        fixture()
    else:
        with subprocess.Popen([sys.executable, __file__, "fixture"]) as app:
            try:
                run(app.pid)
            finally:
                app.terminate()
