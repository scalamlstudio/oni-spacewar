import AppKit
import Foundation
let base = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let names = ["hit-front", "hit-threequarter", "hit-back", "down-front", "down-threequarter", "down-back"]
let width = 1920, height = 1360
let canvas = NSImage(size: NSSize(width: width, height: height))
canvas.lockFocus()
NSColor(calibratedWhite: 0.12, alpha: 1).setFill()
NSRect(x: 0, y: 0, width: width, height: height).fill()
let attrs: [NSAttributedString.Key: Any] = [.font: NSFont.systemFont(ofSize: 24, weight: .medium), .foregroundColor: NSColor.white]
for (i, name) in names.enumerated() {
    let x = (i % 3) * 640, y = (1 - i / 3) * 680
    let image = NSImage(contentsOf: base.appendingPathComponent("mech-rigid-parts-v25-draft-\(name).png"))!
    image.draw(in: NSRect(x: x, y: y, width: 640, height: 640))
    ("DRAFT · \(name.uppercased()) · PROVISIONAL CLIP" as NSString).draw(at: NSPoint(x: x + 20, y: y + 645), withAttributes: attrs)
}
canvas.unlockFocus()
let tiff = canvas.tiffRepresentation!
let bitmap = NSBitmapImageRep(data: tiff)!
let data = bitmap.representation(using: .png, properties: [:])!
try data.write(to: base.appendingPathComponent("mech-rigid-parts-pose-board-v25-draft.png"))
