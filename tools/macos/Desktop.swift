// Wine cannot enumerate native Mac windows or the Finder desktop. Exchange only
// rectangles and a requested 32px icon with this launch's private directory.
import AppKit
import UniformTypeIdentifiers

let files = FileManager.default
let folder = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let parent = Int32(CommandLine.arguments[2])!
func file(_ name: String) -> URL { folder.appendingPathComponent(name) }

func windows() -> [(Int, CGRect)] {
    let list = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as? [[String: Any]] ?? []
    return list.compactMap { item in
        guard item[kCGWindowLayer as String] as? Int == 0,
              let id = item[kCGWindowNumber as String] as? Int,
              let bounds = item[kCGWindowBounds as String] as? [String: Any],
              let rect = CGRect(dictionaryRepresentation: bounds as CFDictionary),
              rect.width >= 20, rect.height >= 20 else { return nil }
        let own = (item[kCGWindowOwnerName as String] as? String)?.lowercased() == "pokelife"
        return (own ? 0 : id, rect)
    }
}

// Only manual play may trigger the initial Finder automation prompt.
let finder = NSAppleScript(source: """
    tell application "Finder"
        set iconSide to icon size of icon view options of desktop window
        set icons to {}
        repeat with entry in (get items of desktop)
            try
                set {px, py} to desktop position of entry
                set ext to name extension of entry
                if ext is missing value then set ext to ""
                set end of icons to {px, py, ext, (class of entry is folder)}
            end try
            if (count icons) ≥ 80 then exit repeat
        end repeat
        return {iconSide, icons}
    end tell
    """)
var permitted = false
func icon(_ request: [Int]) -> Data {
    guard request.count == 5, request[0] != 0 || permitted else { return Data() }
    var error: NSDictionary?
    guard let result = finder?.executeAndReturnError(&error), error == nil,
          let size = result.atIndex(1), let entries = result.atIndex(2), entries.numberOfItems > 0 else {
        permitted = false
        return Data()
    }
    permitted = true
    let side = min(256, max(16, Int(size.int32Value)))
    let covers = windows()
    for i in (1...entries.numberOfItems).shuffled() {
        guard let entry = entries.atIndex(i), let px = entry.atIndex(1), let py = entry.atIndex(2) else { continue }
        let x = Int(px.int32Value), y = Int(py.int32Value)
        let area = CGRect(x: x-side/2, y: y-side/2, width: side, height: side)
        guard x >= request[1], x < request[2], y >= request[3], y < request[4],
              !covers.contains(where: { $0.1.intersects(area) }) else { continue }
        let ext = entry.atIndex(3)?.stringValue ?? ""
        let type: UTType = entry.atIndex(4)?.booleanValue == true ? .folder : (UTType(filenameExtension: ext) ?? .data)
        let image = NSWorkspace.shared.icon(for: type)
        var rect = CGRect(x: 0, y: 0, width: 32, height: 32)
        guard let cg = image.cgImage(forProposedRect: &rect, context: nil, hints: nil),
              let dc = CGContext(data: nil, width: 32, height: 32, bitsPerComponent: 8, bytesPerRow: 128,
                  space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGBitmapInfo.byteOrder32Little.rawValue |
                    CGImageAlphaInfo.premultipliedFirst.rawValue) else { continue }
        dc.draw(cg, in: rect)
        var data = Data("\(x) \(y) \(side)\n".utf8)
        data.append(Data(bytes: dc.data!, count: 4096))
        return data
    }
    return Data()
}

var last = ""
while getppid() == parent {
    autoreleasepool {
        let scene = windows().map { id, r in
            "\(id) \(Int(r.minX)) \(Int(r.minY)) \(Int(r.maxX)) \(Int(r.maxY))"
        }.joined(separator: "\n")
        if scene != last || !files.fileExists(atPath: file("windows").path) {
            try? scene.write(to: file("windows"), atomically: true, encoding: .utf8)
            last = scene
        }
        if let raw = try? String(contentsOf: file("request"), encoding: .utf8) {
            try? files.removeItem(at: file("request"))
            let parts = raw.split(separator: " ")
            if let token = parts.first, UInt64(token) != nil {
                let data = icon(parts.dropFirst().compactMap { Int($0) })
                try? data.write(to: file("reply-\(token)"), options: .atomic)
            }
        }
    }
    Thread.sleep(forTimeInterval: 0.25)
}
for name in (try? files.contentsOfDirectory(atPath: folder.path)) ?? [] where
    ["windows", "request", "pending"].contains(name) || name.hasPrefix("reply-") {
    try? files.removeItem(at: file(name))
}
rmdir(folder.path)
