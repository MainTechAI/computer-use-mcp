// Desktop reads and global input for the Rust server. Reads one JSON request,
// {"method": ..., "params": ...}, from stdin and writes one JSON reply.
import AppKit
import ApplicationServices
import CoreGraphics
import Foundation

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

func emit(_ result: Any) -> Never {
    guard let data = try? JSONSerialization.data(withJSONObject: result) else { fail("Invalid desktop result.") }
    FileHandle.standardOutput.write(data)
    exit(0)
}

guard let request = try? JSONSerialization.jsonObject(with: FileHandle.standardInput.readDataToEndOfFile()) as? [String: Any],
      let method = request["method"] as? String,
      let params = request["params"] as? [String: Any] else { fail("Invalid desktop request.") }

func number(_ key: String) -> Double? { (params[key] as? NSNumber)?.doubleValue }
func integer(_ key: String, _ fallback: Int) -> Int { (params[key] as? NSNumber)?.intValue ?? fallback }

func rectangle(_ r: CGRect) -> [String: Any] {
    ["x": Int(r.origin.x), "y": Int(r.origin.y), "width": Int(r.width), "height": Int(r.height)]
}

func cursor() -> CGPoint { CGEvent(source: nil)?.location ?? .zero }
func json(_ p: CGPoint) -> [String: Any] { ["x": Int(p.x), "y": Int(p.y)] }

func point(_ x: String, _ y: String) -> CGPoint? {
    guard let px = number(x), let py = number(y) else { return nil }
    return CGPoint(x: px, y: py)
}

func onScreenWindows() -> [[String: Any]] {
    CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
}

func bounds(_ info: [String: Any]) -> CGRect? {
    guard let b = info[kCGWindowBounds as String] as? [String: Any] else { return nil }
    return CGRect(dictionaryRepresentation: b as CFDictionary)
}

func listWindows() -> [[String: Any]] {
    let front = NSWorkspace.shared.frontmostApplication?.processIdentifier ?? -1
    var result: [[String: Any]] = []
    for info in onScreenWindows() {
        guard (info[kCGWindowLayer as String] as? Int ?? 0) == 0 else { continue }
        let owner = info[kCGWindowOwnerName as String] as? String ?? ""
        let title = info[kCGWindowName as String] as? String ?? ""
        if owner.isEmpty && title.isEmpty { continue }
        let pid = info[kCGWindowOwnerPID as String] as? Int32 ?? 0
        result.append([
            "id": String(info[kCGWindowNumber as String] as? Int ?? 0),
            "pid": Int(pid),
            "processName": owner,
            "title": title.isEmpty ? owner : title,
            "bounds": rectangle(bounds(info) ?? .zero),
            "isMinimized": false,
            "isFocused": pid == front,
        ])
    }
    return result
}

func activeWindow() -> Any {
    let windows = listWindows()
    return windows.first(where: { $0["isFocused"] as? Bool == true }) ?? windows.first ?? NSNull()
}

func status() -> [String: Any] {
    var count: UInt32 = 0
    CGGetActiveDisplayList(0, nil, &count)
    var ids = [CGDirectDisplayID](repeating: 0, count: Int(count))
    CGGetActiveDisplayList(count, &ids, &count)
    var all = CGRect.null
    var displays: [[String: Any]] = []
    for (index, id) in ids.enumerated() {
        let frame = CGDisplayBounds(id)
        var scale = 1.0
        if let mode = CGDisplayCopyDisplayMode(id), frame.width > 0 {
            scale = Double(mode.pixelWidth) / Double(frame.width)
        }
        all = all.union(frame)
        displays.append([
            "index": index,
            "id": String(id),
            "name": "Display \(index + 1)",
            "primary": id == CGMainDisplayID(),
            "bounds": rectangle(frame),
            "workArea": rectangle(frame),
            "scaleFactor": (scale * 100).rounded() / 100,
        ])
    }
    let trusted = AXIsProcessTrusted()
    let screen = CGPreflightScreenCaptureAccess()
    return [
        "platform": "macos",
        "driverName": "macos-coregraphics",
        "dpiAware": true,
        "virtualBounds": rectangle(all.isNull ? .zero : all),
        "displays": displays,
        "cursor": json(cursor()),
        "activeWindow": activeWindow(),
        "permissions": [
            "screenCapture": screen ? "granted" : "denied",
            "inputControl": trusted ? "granted" : "denied",
            "accessibility": trusted ? "granted" : "denied",
            "notes": trusted && screen
                ? "macOS CoreGraphics & Accessibility ready."
                : "Grant Accessibility and Screen Recording permissions in System Settings > Privacy & Security.",
        ],
    ]
}

func mouse(_ type: CGEventType, _ at: CGPoint, _ button: CGMouseButton = .left, clicks: Int? = nil) {
    let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: at, mouseButton: button)
    if let clicks = clicks { event?.setIntegerValueField(.mouseEventClickState, value: Int64(clicks)) }
    event?.post(tap: .cghidEventTap)
}

func buttonEvents() -> (down: CGEventType, up: CGEventType, button: CGMouseButton) {
    switch params["button"] as? String {
    case "right": return (.rightMouseDown, .rightMouseUp, .right)
    case "middle": return (.otherMouseDown, .otherMouseUp, .center)
    default: return (.leftMouseDown, .leftMouseUp, .left)
    }
}

func key(_ down: Bool, flags: CGEventFlags? = nil) {
    guard let code = params["code"] as? NSNumber else { fail("Missing key code.") }
    let event = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(code.uint16Value), keyDown: down)
    if let flags = flags { event?.flags = flags }
    event?.post(tap: .cghidEventTap)
}

func pressKey() {
    var flags: CGEventFlags = []
    for name in params["modifiers"] as? [String] ?? [] {
        switch name {
        case "meta": flags.insert(.maskCommand)
        case "ctrl": flags.insert(.maskControl)
        case "alt": flags.insert(.maskAlternate)
        case "shift": flags.insert(.maskShift)
        default: fail("Unknown key modifier.")
        }
    }
    for _ in 0..<max(1, min(100, integer("repeat", 1))) {
        key(true, flags: flags)
        usleep(12_000)
        key(false, flags: flags)
        usleep(20_000)
    }
}

switch method {
case "getStatus":
    emit(status())
case "getCursorPosition":
    emit(json(cursor()))
case "getActiveWindow":
    emit(["window": activeWindow()])
case "listWindows":
    emit(["windows": listWindows()])
case "windowAtPoint":
    guard let at = point("x", "y") else { fail("Missing coordinates.") }
    // The list is front to back and includes floating windows and menus.
    let hit = onScreenWindows().first(where: { bounds($0)?.contains(at) == true })
    let id = hit?[kCGWindowNumber as String] as? Int
    emit(["id": id.map { String($0) as Any } ?? NSNull()])
case "mouseMove":
    guard let at = point("x", "y") else { fail("Missing coordinates.") }
    mouse(.mouseMoved, at)
    emit(json(at))
case "mouseClick":
    let at = point("x", "y") ?? cursor()
    let (down, up, button) = buttonEvents()
    mouse(.mouseMoved, at)
    usleep(15_000)
    for click in 1...max(1, min(3, integer("clickCount", 1))) {
        mouse(down, at, button, clicks: click)
        usleep(15_000)
        mouse(up, at, button, clicks: click)
        usleep(35_000)
    }
    emit(json(at))
case "mouseDown", "mouseUp":
    let at = point("x", "y") ?? cursor()
    let (down, up, button) = buttonEvents()
    mouse(method == "mouseDown" ? down : up, at, button)
    emit(json(at))
case "mouseDrag":
    guard let start = point("fromX", "fromY"), let end = point("toX", "toY") else { fail("Missing coordinates.") }
    let steps = max(5, min(60, integer("steps", 20)))
    let pause = UInt32(max(3_000, integer("durationMs", 250) * 1_000 / steps))
    mouse(.mouseMoved, start)
    usleep(20_000)
    mouse(.leftMouseDown, start)
    usleep(30_000)
    for step in 1...steps {
        let t = CGFloat(step) / CGFloat(steps)
        mouse(.leftMouseDragged, CGPoint(x: start.x + (end.x - start.x) * t, y: start.y + (end.y - start.y) * t))
        usleep(pause)
    }
    mouse(.leftMouseUp, end)
    emit(json(end))
case "mouseScroll":
    if let at = point("x", "y") { mouse(.mouseMoved, at) }
    let lines = { (axis: String) in Int32((-(number(axis) ?? 0) / 40).rounded()) }
    CGEvent(scrollWheelEvent2Source: nil, units: .line, wheelCount: 2,
            wheel1: lines("deltaY"), wheel2: lines("deltaX"), wheel3: 0)?.post(tap: .cghidEventTap)
    emit(json(cursor()))
case "typeText":
    guard let text = params["text"] as? String else { fail("Missing text.") }
    for unit in text.utf16 {
        var code = unit
        for down in [true, false] {
            let event = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down)
            event?.keyboardSetUnicodeString(stringLength: 1, unicodeString: &code)
            event?.post(tap: .cghidEventTap)
        }
    }
    emit([:] as [String: Any])
case "keyPress":
    pressKey()
    emit([:] as [String: Any])
case "keyDown", "keyUp":
    key(method == "keyDown")
    emit([:] as [String: Any])
case "keyHold":
    key(true)
    usleep(UInt32(max(10, min(10_000, integer("durationMs", 300)))) * 1_000)
    key(false)
    emit([:] as [String: Any])
case "setClipboard":
    guard let text = params["text"] as? String else { fail("Missing text.") }
    NSPasteboard.general.clearContents()
    guard NSPasteboard.general.setString(text, forType: .string) else { fail("Could not write the clipboard.") }
    emit([:] as [String: Any])
default:
    fail("Unsupported desktop operation.")
}
