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

func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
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
while next < queue.count && controls.count < 250 {
    let (el, path) = queue[next]
    next += 1
    var owner: pid_t = 0
    guard AXUIElementGetPid(el, &owner) == .success, owner == pid,
          let role = attribute(el, "AXRole") as? String,
          attribute(el, "AXSubrole") as? String != "AXSecureTextField",
          attribute(el, "AXProtectedContent") as? Bool != true,
          attribute(el, "AXHidden") as? Bool != true else { continue }
    let children = attribute(el, "AXChildren") as? [AXUIElement] ?? []
    for (i, child) in children.enumerated() {
        if queue.count >= 2500 { truncated = true; break }
        queue.append((child, path + "." + String(i)))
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
        controls.append(item)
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
guard action == "inspect" else { fail("Stale or unavailable AX control. Inspect again.") }
emit(["controls": controls, "truncated": truncated || next < queue.count])
