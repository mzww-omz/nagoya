// Native macOS window/focus observer for the Nagoya Stable laboratory.
// Prints one JSON object describing visible windows and the frontmost
// application. Does not require Screen Recording permission for window
// metadata; screenshots and input are handled separately by the GUI lab.

import AppKit
import CoreGraphics
import Foundation

struct WindowRecord: Codable {
    let window_id: Int
    let pid: Int
    let owner: String
    let title: String
    let layer: Int
    let onscreen: Bool
    let x: Double
    let y: Double
    let width: Double
    let height: Double
}

struct Output: Codable {
    let frontmost_pid: Int
    let frontmost_app: String
    let windows: [WindowRecord]
}

let options: CGWindowListOption = [.optionAll]
var windows: [WindowRecord] = []
if let list = CGWindowListCopyWindowInfo(options, kCGNullWindowID) as? [[String: Any]] {
    for w in list {
        let id = w[kCGWindowNumber as String] as? Int ?? 0
        let pid = w[kCGWindowOwnerPID as String] as? Int ?? 0
        let owner = w[kCGWindowOwnerName as String] as? String ?? ""
        let title = w[kCGWindowName as String] as? String ?? ""
        let layer = w[kCGWindowLayer as String] as? Int ?? 0
        let onscreen = (w[kCGWindowIsOnscreen as String] as? Int ?? 0) != 0
        let bounds = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
        let x = bounds["X"] as? Double ?? 0
        let y = bounds["Y"] as? Double ?? 0
        let width = bounds["Width"] as? Double ?? 0
        let height = bounds["Height"] as? Double ?? 0
        windows.append(WindowRecord(window_id: id, pid: pid, owner: owner, title: title,
                                    layer: layer, onscreen: onscreen,
                                    x: x, y: y, width: width, height: height))
    }
}
let front = NSWorkspace.shared.frontmostApplication
let output = Output(frontmost_pid: Int(front?.processIdentifier ?? 0),
                    frontmost_app: front?.localizedName ?? "",
                    windows: windows)
let encoder = JSONEncoder()
encoder.outputFormatting = [.sortedKeys]
if let data = try? encoder.encode(output), let text = String(data: data, encoding: .utf8) {
    print(text)
} else {
    fputs("failed to encode window list\n", stderr)
    exit(1)
}
