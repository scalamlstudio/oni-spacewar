import AppKit
import Foundation
let p = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let previous=NSImage(contentsOf:p.appendingPathComponent("meshy-comparison-v94.png"))!
let current=NSImage(contentsOf:p.appendingPathComponent("meshy-comparison-v95.png"))!
let output=NSImage(size:NSSize(width:800,height:2640)); output.lockFocus()
previous.draw(in:NSRect(x:0,y:0,width:400,height:2640),from:NSRect(x:0,y:0,width:400,height:2640),operation:.copy,fraction:1)
current.draw(in:NSRect(x:400,y:0,width:400,height:2640),from:NSRect(x:400,y:0,width:400,height:2640),operation:.copy,fraction:1)
output.unlockFocus()
let rep=NSBitmapImageRep(data:output.tiffRepresentation!)!
try! rep.representation(using:.png,properties:[:])!.write(to:p.appendingPathComponent("meshy-comparison-v95.png"))
