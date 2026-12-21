// Native macOS GUI observability helper for the Nagoya Stable laboratory.
// Commands:
//   observe
//   permissions [--request]
//   screenshot <path> [--window-id <id>] [--pid <pid>]
//   input click <x> <y>
//   input move <x> <y>
//   input key <keycode> [--cmd] [--shift] [--option] [--control]
//   input type <text>
//   focus <pid>
//   ocr <image.png>
//   list-windows
//
// Uses CoreGraphics/AppKit/ApplicationServices/Vision. Accessibility and
// Screen Recording permissions are never bypassed; commands return exit
// code 3 with `permission_denied: ...` when macOS authorization is absent.

import AppKit
import ApplicationServices
import CoreGraphics
import Foundation
import Vision

func jsonOut(_ object: Any) {
    if let data = try? JSONSerialization.data(withJSONObject: object, options: [.sortedKeys]),
       let text = String(data: data, encoding: .utf8) {
        print(text)
    }
}

func fail(_ message: String, code: Int32 = 1) -> Never {
    FileHandle.standardError.write((message + "\n").data(using: .utf8)!)
    exit(code)
}

struct WindowRecord {
    let windowID: Int
    let pid: Int
    let owner: String
    let title: String
    let layer: Int
    let onscreen: Bool
    let x: Double
    let y: Double
    let width: Double
    let height: Double
    let alpha: Double

    func asDictionary() -> [String: Any] {
        return [
            "window_id": windowID,
            "pid": pid,
            "owner": owner,
            "title": title,
            "layer": layer,
            "onscreen": onscreen,
            "x": x,
            "y": y,
            "width": width,
            "height": height,
            "alpha": alpha,
        ]
    }
}

func listWindows() -> [WindowRecord] {
    var out: [WindowRecord] = []
    guard let list = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] else {
        return out
    }
    for w in list {
        let id = w[kCGWindowNumber as String] as? Int ?? 0
        let pid = w[kCGWindowOwnerPID as String] as? Int ?? 0
        let owner = w[kCGWindowOwnerName as String] as? String ?? ""
        let title = w[kCGWindowName as String] as? String ?? ""
        let layer = w[kCGWindowLayer as String] as? Int ?? 0
        let onscreen = (w[kCGWindowIsOnscreen as String] as? Int ?? 0) != 0
        let alpha = w[kCGWindowAlpha as String] as? Double ?? 1.0
        let bounds = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
        let x = bounds["X"] as? Double ?? 0
        let y = bounds["Y"] as? Double ?? 0
        let width = bounds["Width"] as? Double ?? 0
        let height = bounds["Height"] as? Double ?? 0
        out.append(WindowRecord(windowID: id, pid: pid, owner: owner, title: title,
                                layer: layer, onscreen: onscreen, x: x, y: y,
                                width: width, height: height, alpha: alpha))
    }
    return out
}

func permissionsDictionary() -> [String: Any] {
    let front = NSWorkspace.shared.frontmostApplication
    return [
        "accessibility": AXIsProcessTrusted(),
        "screen_recording": CGPreflightScreenCaptureAccess(),
        "frontmost_pid": Int(front?.processIdentifier ?? 0),
        "frontmost_app": front?.localizedName ?? "",
    ]
}

func commandObserve() {
    var record = permissionsDictionary()
    record["windows"] = listWindows().map { $0.asDictionary() }
    jsonOut(record)
}

func commandPermissions(request: Bool) {
    if request {
        let options = [kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary
        _ = AXIsProcessTrustedWithOptions(options)
        _ = CGRequestScreenCaptureAccess()
    }
    jsonOut(permissionsDictionary())
}

func commandWindows() {
    jsonOut(["windows": listWindows().map { $0.asDictionary() }])
}

func firstOnscreenWindow(forPid pid: Int) -> WindowRecord? {
    let candidates = listWindows().filter { $0.pid == pid && $0.onscreen && $0.width > 50 && $0.height > 50 }
    return candidates.sorted { ($0.width * $0.height) > ($1.width * $1.height) }.first
}

func commandScreenshot(_ args: [String]) {
    guard args.count >= 1 else { fail("usage: screenshot <path> [--window-id <id>] [--pid <pid>]") }
    let path = args[0]
    var windowID: Int? = nil
    var selectorProvided = false
    var selectorDesc = ""
    var index = 1
    while index < args.count {
        if args[index] == "--window-id", index + 1 < args.count {
            selectorProvided = true
            selectorDesc = "window-id \(args[index + 1])"
            windowID = Int(args[index + 1])
            index += 2
        } else if args[index] == "--pid", index + 1 < args.count {
            selectorProvided = true
            selectorDesc = "pid \(args[index + 1])"
            if let pid = Int(args[index + 1]), let win = firstOnscreenWindow(forPid: pid) {
                windowID = win.windowID
            }
            index += 2
        } else {
            index += 1
        }
    }
    if selectorProvided && windowID == nil {
        fail("window_not_found: \(selectorDesc)")
    }
    if !CGPreflightScreenCaptureAccess() {
        fail("permission_denied: screen_recording", code: 3)
    }
    var procArgs = ["-x"]
    if let id = windowID {
        procArgs += ["-l", String(id)]
    }
    procArgs.append(path)
    let proc = Process()
    proc.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
    proc.arguments = procArgs
    do {
        try proc.run()
        proc.waitUntilExit()
    } catch {
        fail("screencapture launch failed: \(error)")
    }
    if proc.terminationStatus != 0 {
        fail("screencapture exited \(proc.terminationStatus)")
    }
    jsonOut(["ok": true, "path": path, "window_id": windowID as Any])
}

func requireAccessibility() {
    if !AXIsProcessTrusted() {
        fail("permission_denied: accessibility", code: 3)
    }
}

func postMouse(_ type: CGEventType, _ point: CGPoint) {
    guard let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: point, mouseButton: .left) else {
        fail("failed to create mouse event")
    }
    // Real monotonic timestamps and motion deltas: SDL-based clients
    // (osu!lazer) otherwise drop synthetic motion events carrying
    // timestamp 0 / zero deltas. Deltas are relative to the current
    // cursor location so real pointer motion between synthetic events
    // stays in sync.
    event.timestamp = DispatchTime.now().uptimeNanoseconds
    if type == .mouseMoved || type == .leftMouseDragged {
        let previous = CGEvent(source: nil)?.location ?? point
        let dx = max(-32767.0, min(32767.0, Double(point.x - previous.x)))
        let dy = max(-32767.0, min(32767.0, Double(point.y - previous.y)))
        event.setIntegerValueField(.mouseEventDeltaX, value: Int64(dx))
        event.setIntegerValueField(.mouseEventDeltaY, value: Int64(dy))
    }
    event.post(tap: .cghidEventTap)
}

let usKeyMap: [Character: (UInt16, Bool)] = [
    "a": (0, false), "s": (1, false), "d": (2, false), "f": (3, false),
    "h": (4, false), "g": (5, false), "z": (6, false), "x": (7, false),
    "c": (8, false), "v": (9, false), "b": (11, false), "q": (12, false),
    "w": (13, false), "e": (14, false), "r": (15, false), "y": (16, false),
    "t": (17, false), "1": (18, false), "2": (19, false), "3": (20, false),
    "4": (21, false), "6": (22, false), "5": (23, false), "=": (24, false),
    "9": (25, false), "7": (26, false), "-": (27, false), "8": (28, false),
    "0": (29, false), "]": (30, false), "o": (31, false), "u": (32, false),
    "[": (33, false), "i": (34, false), "p": (35, false), "l": (37, false),
    "j": (38, false), "'": (39, false), "k": (40, false), ";": (41, false),
    "\\": (42, false), ",": (43, false), "/": (44, false), "n": (45, false),
    "m": (46, false), ".": (47, false), " ": (49, false), "`": (50, false),
    "!": (18, true), "@": (19, true), "#": (20, true), "$": (21, true),
    "%": (23, true), "^": (22, true), "&": (28, true), "*": (28, true),
    "(": (25, true), ")": (29, true), "_": (27, true), "+": (24, true),
    "{": (33, true), "}": (30, true), "|": (42, true), ":": (41, true),
    "\"": (39, true), "<": (43, true), ">": (47, true), "?": (44, true),
    "~": (50, true),
]

func postPhysicalKey(_ code: UInt16, shift: Bool) {
    let flags: CGEventFlags = shift ? [.maskShift] : []
    if let down = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true),
       let up = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false) {
        down.flags = flags
        up.flags = flags
        down.post(tap: .cghidEventTap)
        usleep(20_000)
        up.post(tap: .cghidEventTap)
    }
}

func postUnicodeText(_ text: String) {
    // Wine/osu! ignores keyboardSetUnicodeString events; physical
    // keycodes with the US layout work reliably for ASCII input.
    for ch in text {
        if let mapped = usKeyMap[ch] {
            postPhysicalKey(mapped.0, shift: mapped.1)
        } else if let lower = ch.lowercased().first, let mapped = usKeyMap[lower] {
            postPhysicalKey(mapped.0, shift: true)
        } else {
            let utf16 = Array(String(ch).utf16)
            if let down = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: true),
               let up = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: false) {
                down.keyboardSetUnicodeString(stringLength: utf16.count, unicodeString: utf16)
                up.keyboardSetUnicodeString(stringLength: utf16.count, unicodeString: utf16)
                down.post(tap: .cghidEventTap)
                usleep(20_000)
                up.post(tap: .cghidEventTap)
            }
        }
        usleep(10_000)
    }
}

func commandInput(_ args: [String]) {
    guard args.count >= 1 else { fail("usage: input click|move|key|type|type-stdin ...") }
    requireAccessibility()
    let action = args[0]
    switch action {
    case "move", "click":
        guard args.count >= 3, let x = Double(args[1]), let y = Double(args[2]) else {
            fail("usage: input \(action) <x> <y>")
        }
        let point = CGPoint(x: x, y: y)
        postMouse(.mouseMoved, point)
        usleep(40_000)
        if action == "click" {
            postMouse(.leftMouseDown, point)
            usleep(40_000)
            postMouse(.leftMouseUp, point)
        }
        jsonOut(["ok": true, "action": action, "x": x, "y": y])
    case "warp":
        // Move the system cursor without generating a synthetic event;
        // used to re-synchronise the OS cursor with a client's tracked
        // pointer position between injected events.
        guard args.count >= 3, let x = Double(args[1]), let y = Double(args[2]) else {
            fail("usage: input warp <x> <y>")
        }
        CGWarpMouseCursorPosition(CGPoint(x: x, y: y))
        jsonOut(["ok": true, "action": "warp", "x": x, "y": y])
    case "key":
        guard args.count >= 2, let code = UInt16(args[1]) else {
            fail("usage: input key <keycode> [--cmd] [--shift] [--option] [--control]")
        }
        var flags: CGEventFlags = []
        for arg in args.dropFirst(2) {
            switch arg {
            case "--cmd": flags.insert(.maskCommand)
            case "--shift": flags.insert(.maskShift)
            case "--option": flags.insert(.maskAlternate)
            case "--control": flags.insert(.maskControl)
            default: break
            }
        }
        // Hold the physical modifier keys alongside the flags: SDL-based
        // clients (osu!lazer) read modifier state from key events, not
        // only from the flags on the chorded key event.
        var modifierKeys: [UInt16] = []
        if flags.contains(.maskCommand) { modifierKeys.append(55) }
        if flags.contains(.maskShift) { modifierKeys.append(56) }
        if flags.contains(.maskAlternate) { modifierKeys.append(58) }
        if flags.contains(.maskControl) { modifierKeys.append(59) }
        for modifierKey in modifierKeys {
            if let down = CGEvent(keyboardEventSource: nil, virtualKey: modifierKey, keyDown: true) {
                down.flags = flags
                down.post(tap: .cghidEventTap)
                usleep(20_000)
            }
        }
        if let down = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true),
           let up = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false) {
            down.flags = flags
            up.flags = flags
            down.post(tap: .cghidEventTap)
            usleep(30_000)
            up.post(tap: .cghidEventTap)
        }
        for modifierKey in modifierKeys.reversed() {
            if let up = CGEvent(keyboardEventSource: nil, virtualKey: modifierKey, keyDown: false) {
                up.post(tap: .cghidEventTap)
                usleep(20_000)
            }
        }
        jsonOut(["ok": true, "action": "key", "keycode": Int(code)])
    case "type":
        guard args.count >= 2 else { fail("usage: input type <text>") }
        let text = args[1]
        postUnicodeText(text)
        jsonOut(["ok": true, "action": "type", "characters": text.count])
    case "type-stdin":
        // Credentials are passed via stdin so they never appear in argv/ps.
        let data = FileHandle.standardInput.readDataToEndOfFile()
        let text = String(data: data, encoding: .utf8) ?? ""
        let cleaned = text.hasSuffix("\n") ? String(text.dropLast()) : text
        postUnicodeText(cleaned)
        jsonOut(["ok": true, "action": "type-stdin", "characters": cleaned.count])
    case "clear":
        // Delete a bounded number of characters from the focused field.
        guard args.count >= 2, let count = Int(args[1]) else { fail("usage: input clear <count>") }
        for _ in 0..<max(0, count) {
            postPhysicalKey(51, shift: false)
            usleep(10_000)
        }
        jsonOut(["ok": true, "action": "clear", "count": count])
    case "timeline":
        // Execute a local timeline read from stdin, one event per line:
        //   <at_ms> click <x> <y>
        //   <at_ms> move <x> <y>
        //   <at_ms> key <keycode> [hold_ms]
        // Delays are relative to the start of the timeline (process
        // launch overhead is constant and small). Bounded to 4096
        // events so a malformed input cannot run unbounded work.
        let data = FileHandle.standardInput.readDataToEndOfFile()
        let text = String(data: data, encoding: .utf8) ?? ""
        struct TimelineEvent {
            let atNs: UInt64
            let kind: String
            let x: Double
            let y: Double
            let key: UInt16
            let holdMs: UInt32
        }
        var events: [TimelineEvent] = []
        for line in text.split(separator: "\n") {
            let parts = line.split(separator: " ").map(String.init)
            guard parts.count >= 3, let atMs = Double(parts[0]),
                  atMs >= 0, atMs <= 3_600_000 else { continue }
            let atNs = UInt64(atMs * 1_000_000.0)
            if parts[1] == "click" || parts[1] == "move" {
                guard parts.count >= 4, let x = Double(parts[2]), let y = Double(parts[3]) else { continue }
                events.append(TimelineEvent(atNs: atNs, kind: parts[1], x: x, y: y, key: 0, holdMs: 0))
            } else if parts[1] == "key", let code = UInt16(parts[2]) {
                let parsedHold = parts.count >= 4 ? UInt32(parts[3]) : nil
                let hold = min(max(parsedHold ?? 15, 5), 500)
                events.append(TimelineEvent(atNs: atNs, kind: "key", x: 0, y: 0, key: code, holdMs: hold))
            }
            if events.count >= 4096 { break }
        }
        events.sort { $0.atNs < $1.atNs }
        let start = DispatchTime.now().uptimeNanoseconds
        var executed = 0
        for ev in events {
            let target = start + ev.atNs
            while true {
                let now = DispatchTime.now().uptimeNanoseconds
                if now >= target { break }
                let remaining = target - now
                let waitUs = useconds_t(min(remaining / 1000, UInt64(2_000)))
                if waitUs == 0 { break }
                usleep(waitUs)
            }
            switch ev.kind {
            case "click":
                let point = CGPoint(x: ev.x, y: ev.y)
                postMouse(.mouseMoved, point)
                usleep(3_000)
                postMouse(.leftMouseDown, point)
                usleep(5_000)
                postMouse(.leftMouseUp, point)
            case "move":
                postMouse(.mouseMoved, CGPoint(x: ev.x, y: ev.y))
            case "key":
                if let down = CGEvent(keyboardEventSource: nil, virtualKey: ev.key, keyDown: true),
                   let up = CGEvent(keyboardEventSource: nil, virtualKey: ev.key, keyDown: false) {
                    down.post(tap: .cghidEventTap)
                    usleep(ev.holdMs * 1_000)
                    up.post(tap: .cghidEventTap)
                }
            default:
                break
            }
            executed += 1
        }
        jsonOut(["ok": true, "action": "timeline", "events": executed])
    default:
        fail("unknown input action: \(action)")
    }
}

func axAttributeString(_ element: AXUIElement, _ attribute: String) -> String {
    var value: CFTypeRef?
    let err = AXUIElementCopyAttributeValue(element, attribute as CFString, &value)
    guard err == .success, let v = value else { return "" }
    if let s = v as? String { return s }
    return ""
}

func findAXButton(_ element: AXUIElement, title: String, depth: Int) -> AXUIElement? {
    if depth > 10 { return nil }
    let role = axAttributeString(element, kAXRoleAttribute as String)
    let candidates = [
        axAttributeString(element, kAXTitleAttribute as String),
        axAttributeString(element, kAXDescriptionAttribute as String),
        axAttributeString(element, kAXValueAttribute as String),
    ]
    if role == kAXButtonRole as String && candidates.contains(where: { $0.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() == title.lowercased() }) {
        return element
    }
    var childrenValue: CFTypeRef?
    if AXUIElementCopyAttributeValue(element, kAXChildrenAttribute as CFString, &childrenValue) == .success,
       let children = childrenValue as? [AXUIElement] {
        for child in children {
            if let found = findAXButton(child, title: title, depth: depth + 1) {
                return found
            }
        }
    }
    return nil
}

func commandAXPress(_ args: [String]) {
    guard args.count >= 3, let pid = Int32(args[0]) else {
        fail("usage: ax-press <pid> <window-title-substring> <button-title>")
    }
    requireAccessibility()
    let windowFilter = args[1]
    let buttonTitle = args[2]
    let app = AXUIElementCreateApplication(pid)
    _ = AXUIElementSetAttributeValue(app, kAXFrontmostAttribute as CFString, kCFBooleanTrue)
    var windowsValue: CFTypeRef?
    let wErr = AXUIElementCopyAttributeValue(app, kAXWindowsAttribute as CFString, &windowsValue)
    guard wErr == .success, let windows = windowsValue as? [AXUIElement] else {
        jsonOut(["ok": false, "error": "no accessibility windows", "ax_error": Int(wErr.rawValue)])
        return
    }
    var matchedWindow = false
    for win in windows {
        let title = axAttributeString(win, kAXTitleAttribute as String)
        if title.lowercased().contains(windowFilter.lowercased()) {
            matchedWindow = true
            if let button = findAXButton(win, title: buttonTitle, depth: 0) {
                let err = AXUIElementPerformAction(button, kAXPressAction as CFString)
                jsonOut(["ok": err == .success, "window": title, "button": buttonTitle, "ax_error": Int(err.rawValue)])
                return
            }
        }
    }
    jsonOut(["ok": false, "error": matchedWindow ? "button not found" : "window not found", "windows": windows.map { axAttributeString($0, kAXTitleAttribute as String) }])
}

func commandFocus(_ args: [String]) {
    guard args.count >= 1, let pid32 = Int32(args[0]) else {
        fail("usage: focus <pid>")
    }
    let pid = Int(pid32)
    if let app = NSRunningApplication(processIdentifier: pid_t(pid32)) {
        let ok = app.activate(options: [.activateAllWindows])
        let axApp = AXUIElementCreateApplication(pid_t(pid32))
        let axErr = AXUIElementSetAttributeValue(axApp, kAXFrontmostAttribute as CFString, kCFBooleanTrue)
        var raised = 0
        var windowsValue: CFTypeRef?
        if AXUIElementCopyAttributeValue(axApp, kAXWindowsAttribute as CFString, &windowsValue) == .success,
           let windows = windowsValue as? [AXUIElement] {
            for window in windows {
                if AXUIElementPerformAction(window, kAXRaiseAction as CFString) == .success {
                    raised += 1
                }
            }
        }
        jsonOut(["ok": ok && axErr == .success, "pid": pid, "activate_ok": ok,
                 "ax_frontmost_error": Int(axErr.rawValue), "windows_raised": raised])
    } else {
        fail("process not found: \(pid)")
    }
}

func commandImageStats(_ args: [String]) {
    guard args.count >= 1 else { fail("usage: image-stats <image.png>") }
    guard let image = NSImage(contentsOfFile: args[0]),
          let tiff = image.tiffRepresentation,
          let rep = NSBitmapImageRep(data: tiff) else {
        fail("cannot decode image: \(args[0])")
    }
    let width = rep.pixelsWide
    let height = rep.pixelsHigh
    let stepX = max(1, width / 96)
    let stepY = max(1, height / 96)
    var sum = 0.0
    var sumSq = 0.0
    var count = 0
    var nonBlack = 0
    var buckets = Set<Int>()
    var y = 0
    while y < height {
        var x = 0
        while x < width {
            if let color = rep.colorAt(x: x, y: y)?.usingColorSpace(.deviceRGB) {
                let luma = 0.2126 * color.redComponent + 0.7152 * color.greenComponent + 0.0722 * color.blueComponent
                sum += luma
                sumSq += luma * luma
                if luma > 0.03 { nonBlack += 1 }
                let r = Int(color.redComponent * 7)
                let g = Int(color.greenComponent * 7)
                let b = Int(color.blueComponent * 7)
                buckets.insert((r << 6) | (g << 3) | b)
                count += 1
            }
            x += stepX
        }
        y += stepY
    }
    if count == 0 { fail("no pixels sampled") }
    let mean = sum / Double(count)
    let variance = max(0.0, sumSq / Double(count) - mean * mean)
    jsonOut([
        "width": width,
        "height": height,
        "sampled_pixels": count,
        "mean_luma": mean,
        "std_luma": variance.squareRoot(),
        "nonblack_fraction": Double(nonBlack) / Double(count),
        "color_buckets": buckets.count,
    ])
}

func commandOCR(_ args: [String]) {
    guard args.count >= 1 else { fail("usage: ocr <image.png>") }
    let url = URL(fileURLWithPath: args[0])
    let request = VNRecognizeTextRequest()
    request.recognitionLevel = .accurate
    request.usesLanguageCorrection = false
    request.recognitionLanguages = ["en-US", "ja-JP"]
    let handler = VNImageRequestHandler(url: url, options: [:])
    do {
        try handler.perform([request])
    } catch {
        fail("ocr failed: \(error)")
    }
    var lines: [[String: Any]] = []
    var texts: [String] = []
    for observation in request.results ?? [] {
        if let top = observation.topCandidates(1).first {
            let bb = observation.boundingBox
            lines.append([
                "text": top.string,
                "confidence": top.confidence,
                "bbox": [bb.origin.x, bb.origin.y, bb.size.width, bb.size.height],
            ])
            texts.append(top.string)
        }
    }
    jsonOut(["texts": texts, "lines": lines])
}

let args = Array(CommandLine.arguments.dropFirst())
guard let command = args.first else {
    commandObserve()
    exit(0)
}
let rest = Array(args.dropFirst())
switch command {
case "observe":
    commandObserve()
case "list-windows":
    commandWindows()
case "permissions":
    commandPermissions(request: rest.contains("--request"))
case "screenshot":
    commandScreenshot(rest)
case "input":
    commandInput(rest)
case "focus":
    commandFocus(rest)
case "ocr":
    commandOCR(rest)
case "ax-press":
    commandAXPress(rest)
case "image-stats":
    commandImageStats(rest)
default:
    fail("unknown command: \(command)")
}
