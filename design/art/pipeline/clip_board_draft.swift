import AppKit
import Foundation
let p=URL(fileURLWithPath:CommandLine.arguments[1],isDirectory:true)
let names=["idle","fly","dash","fire","hit","down"]
let board=NSImage(size:NSSize(width:1280,height:4080))
board.lockFocus(); NSColor(calibratedWhite:0.12,alpha:1).setFill(); NSRect(x:0,y:0,width:1280,height:4080).fill()
let attrs:[NSAttributedString.Key:Any]=[.font:NSFont.systemFont(ofSize:24,weight:.medium),.foregroundColor:NSColor.white]
for (i,name) in names.enumerated() {
 let y=(5-i)*680
 for (col,view) in ["front","back"].enumerated() {
  let x=col*640
  let image=NSImage(contentsOf:p.appendingPathComponent("clip-v4-draft-\(name)-\(view).png"))!
  image.draw(in:NSRect(x:x,y:y,width:640,height:640))
  ("DRAFT · \(name.uppercased()) · \(view.uppercased())" as NSString).draw(at:NSPoint(x:x+20,y:y+645),withAttributes:attrs)
 }
}
board.unlockFocus(); let rep=NSBitmapImageRep(data:board.tiffRepresentation!)!
try rep.representation(using:.png,properties:[:])!.write(to:p.appendingPathComponent("mech-rigid-parts-clips-v4-draft.png"))
