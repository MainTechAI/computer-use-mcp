import Foundation
import ApplicationServices

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

func emit(_ result: [String: Any]) -> Never {
    guard let data = try? JSONSerialization.data(withJSONObject: result) else { fail("Invalid AX result.") }
    FileHandle.standardOutput.write(data)
    exit(0)
}

var incompleteRead = false
func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    let status = AXUIElementCopyAttributeValue(element, name as CFString, &value)
    guard status == .success else {
        if status != .attributeUnsupported && status != .noValue { incompleteRead = true }
        return nil
    }
    return value
}

func frame(_ el: AXUIElement) -> CGRect? {
    guard let position = attribute(el, "AXPosition"), let size = attribute(el, "AXSize"),
          CFGetTypeID(position) == AXValueGetTypeID(), CFGetTypeID(size) == AXValueGetTypeID() else { return nil }
    var rect = CGRect.zero
    guard AXValueGetValue(position as! AXValue, .cgPoint, &rect.origin),
          AXValueGetValue(size as! AXValue, .cgSize, &rect.size) else { return nil }
    return rect
}

guard AXIsProcessTrusted() else { fail("macOS Accessibility permission is required.") }
let input = FileHandle.standardInput.readDataToEndOfFile()
guard let request = try? JSONSerialization.jsonObject(with: input) as? [String: Any],
      let action = request["action"] as? String, let window = request["window"] as? [String: Any],
      let pid = window["pid"] as? Int32, let id = window["id"] as? String,
      let wid = UInt32(id), let title = window["title"] as? String else { fail("Invalid background request.") }

// AX does not expose a public CG window ID. Require one unique title and frame
// match in both window lists, even for an app with multiple identical documents.
let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
func bounds(_ info: [String: Any]) -> CGRect? {
    guard let b = info[kCGWindowBounds as String] as? [String: Any] else { return nil }
    return CGRect(dictionaryRepresentation: b as CFDictionary)
}
let candidates = windows.filter {
    ($0[kCGWindowOwnerPID as String] as? Int32) == pid && ($0[kCGWindowLayer as String] as? Int) == 0
}
guard let info = candidates.first(where: { ($0[kCGWindowNumber as String] as? UInt32) == wid }),
      let rect = bounds(info), let actual = info[kCGWindowName as String] as? String,
      !actual.isEmpty, actual == title,
      candidates.filter({ bounds($0) == rect && ($0[kCGWindowName as String] as? String) == title }).count == 1
else { fail("Cannot identify a unique, titled Mac window. Check Screen Recording permission.") }

let app = AXUIElementCreateApplication(pid)
let matches = (attribute(app, "AXWindows") as? [AXUIElement] ?? []).filter {
    (attribute($0, "AXTitle") as? String) == title && frame($0) == rect
}
guard matches.count == 1 else { fail("No unique matching Accessibility window. Inspect again.") }
var queue: [(AXUIElement, String)] = [(matches[0], "0")]
var controls = [[String: Any]]()
var next = 0
var truncated = false
func normalized(_ text: String) -> String {
    text.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
}
let query = normalized(request["query"] as? String ?? "")
let roles = Set((request["roles"] as? [String] ?? []).map(normalized).filter { !$0.isEmpty })
let offset = request["offset"] as? Int ?? 0
let limit = request["maxControls"] as? Int ?? 250
var total = 0, matched = 0
var available = [String: Int]()
while next < queue.count {
    let (el, path) = queue[next]
    next += 1
    var owner: pid_t = 0
    guard AXUIElementGetPid(el, &owner) == .success else { incompleteRead = true; continue }
    guard owner == pid,
          let role = attribute(el, "AXRole") as? String,
          attribute(el, "AXSubrole") as? String != "AXSecureTextField",
          attribute(el, "AXProtectedContent") as? Bool != true,
          attribute(el, "AXHidden") as? Bool != true else { continue }
    let depth = path.filter { $0 == "." }.count
    let descend = action != "tree" || depth < (request["maxDepth"] as? Int ?? 6)
    let checkDepth = request["requireComplete"] as? Bool == true
    let children = descend || checkDepth ? (attribute(el, "AXChildren") as? [AXUIElement] ?? []) : []
    if !descend && !children.isEmpty { truncated = true }
    for (i, child) in children.enumerated() {
        if !descend { break }
        if queue.count >= 2500 { truncated = true; break }
        queue.append((child, path + "." + String(i)))
    }
    if action == "tree" {
        if !roles.isEmpty && !roles.contains(role.lowercased()) { continue }
        guard let box = frame(el), !box.isEmpty, !box.isInfinite else { continue }
        let offscreen = !rect.intersects(box)
        if offscreen && (request["includeOffscreen"] as? Bool) != true { continue }
        let labels = ["AXTitle", "AXDescription", "AXPlaceholderValue", "AXIdentifier"].compactMap {
            attribute(el, $0) as? String
        }
        let text = role == "AXStaticText" ? (attribute(el, "AXValue") as? String ?? "") : ""
        let name = labels.first(where: { !$0.isEmpty }) ?? text
        if !query.isEmpty && !role.lowercased().contains(query) && !name.lowercased().contains(query) { continue }
        if controls.count >= (request["maxElements"] as? Int ?? 150) { truncated = true; break }
        let enabled = attribute(el, "AXEnabled") as? Bool ?? (role == "AXStaticText")
        var node: [String: Any] = ["ref": controls.count + 1, "depth": depth, "role": role, "name": name,
                         "isEnabled": enabled, "isOffscreen": offscreen,
                         "bounds": ["x": box.minX, "y": box.minY, "width": box.width, "height": box.height],
                         "center": ["x": box.midX.rounded(), "y": box.midY.rounded()]]
        if role == "AXCheckBox", let state = attribute(el, "AXValue") as? NSNumber {
            node["toggleState"] = state.intValue == 0 ? "Off" : state.intValue == 1 ? "On" : "Indeterminate"
        } else if ["AXTextField", "AXTextArea", "AXComboBox"].contains(role),
                  let value = attribute(el, "AXValue") as? String {
            node["value"] = String(value.prefix(160))
            if value.count > 160 { node["valueTruncated"] = true }
        }
        controls.append(node)
        continue
    }
    guard attribute(el, "AXEnabled") as? Bool == true else { continue }
    var actions = [String]()
    var names: CFArray?
    if AXUIElementCopyActionNames(el, &names) == .success,
       (names as? [String])?.contains("AXPress") == true {
        actions.append(role == "AXCheckBox" ? "toggle" : "invoke")
    }
    var writable = DarwinBoolean(false)
    if ["AXTextField", "AXTextArea", "AXComboBox"].contains(role),
       AXUIElementIsAttributeSettable(el, "AXValue" as CFString, &writable) == .success, writable.boolValue {
        actions.append("setValue")
    }
    if actions.isEmpty { continue }
    let name = ["AXTitle", "AXDescription", "AXPlaceholderValue", "AXIdentifier"].compactMap {
        attribute(el, $0) as? String
    }.first(where: { !$0.isEmpty }) ?? ""
    let identifier = attribute(el, "AXIdentifier") as? String ?? ""
    let key = [path, role, identifier, name, String(describing: frame(el))].joined(separator: "\u{0}")
    if action == "inspect" {
        var item: [String: Any] = ["role": role, "name": name, "key": key, "actions": actions]
        if let value = attribute(el, "AXValue") as? String { item["value"] = String(value.prefix(160)) }
        else if let value = attribute(el, "AXValue") as? NSNumber { item["value"] = value.stringValue }
        total += 1
        available[role, default: 0] += 1
        if !roles.isEmpty && !roles.contains(role.lowercased()) { continue }
        let fields = [role, name, item["value"] as? String ?? ""]
        if !query.isEmpty && !fields.contains(where: { $0.lowercased().contains(query) }) { continue }
        matched += 1
        if matched > offset && matched <= offset + limit { controls.append(item) }
    } else if key == request["key"] as? String && actions.contains(action) {
        let status: AXError
        if action == "setValue", let text = request["text"] as? String {
            status = AXUIElementSetAttributeValue(el, "AXValue" as CFString, text as CFString)
        } else if action == "invoke" || action == "toggle" {
            status = AXUIElementPerformAction(el, "AXPress" as CFString)
        } else { fail("Unsupported action.") }
        guard status == .success else { fail("Accessibility action failed. Inspect before retrying.") }
        emit(["dispatched": true])
    }
}
if request["requireComplete"] as? Bool == true && incompleteRead { truncated = true }
if action == "tree" { emit(["window": window, "elements": controls, "truncated": truncated]) }
guard action == "inspect" else { fail("Stale or unavailable AX control. Inspect again.") }
emit(["controls": controls, "truncated": truncated, "totalControls": total, "matchedControls": matched,
      "availableRoles": available])
