import AppKit
import Foundation
let p = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
func img(_ s:String)->NSImage { NSImage(contentsOf:p.appendingPathComponent(s))! }
func drawFit(_ im:NSImage,_ rect:NSRect) {
 let sz=im.size; let k=min(rect.width/sz.width,rect.height/sz.height); let w=sz.width*k; let h=sz.height*k
 im.draw(in:NSRect(x:rect.midX-w/2,y:rect.midY-h/2,width:w,height:h),from:.zero,operation:.sourceOver,fraction:1)
}
func cropped(_ im:NSImage)->NSImage {
 let rep=NSBitmapImageRep(data:im.tiffRepresentation!)!; var minX=rep.pixelsWide, minY=rep.pixelsHigh, maxX=0, maxY=0
 for y in 0..<rep.pixelsHigh { for x in 0..<rep.pixelsWide { if let c=rep.colorAt(x:x,y:y), c.alphaComponent > 0.02 { minX=min(minX,x); maxX=max(maxX,x); minY=min(minY,y); maxY=max(maxY,y) } } }
 let w=maxX-minX+1, h=maxY-minY+1; let out=NSImage(size:NSSize(width:w,height:h)); out.lockFocus()
 im.draw(in:NSRect(x:0,y:0,width:w,height:h),from:NSRect(x:minX,y:rep.pixelsHigh-maxY-1,width:w,height:h),operation:.sourceOver,fraction:1); out.unlockFocus(); return out
}
func title(_ s:String,_ x:CGFloat,_ y:CGFloat) { (s as NSString).draw(at:NSPoint(x:x,y:y),withAttributes:[.font:NSFont.systemFont(ofSize:18),.foregroundColor:NSColor.darkGray]) }
func save(_ image:NSImage,_ name:String) { let rep=NSBitmapImageRep(data:image.tiffRepresentation!)!; try! rep.representation(using:.png,properties:[:])!.write(to:p.appendingPathComponent(name)) }
let views=["front","threequarter","side","back","rearquarter"]
let board=NSImage(size:NSSize(width:800,height:2640)); board.lockFocus(); NSColor(white:0.88,alpha:1).setFill(); NSRect(x:0,y:0,width:800,height:2640).fill()
for (i,n) in views.enumerated() { let y=CGFloat(2200-i*440); title("\(n.uppercased()) — CONCEPT",12,y+415); title("DRAFT MODEL",412,y+415); drawFit(img("../default-reference-\(n)-v3.png"),NSRect(x:20,y:y+15,width:360,height:385)); drawFit(cropped(img("meshy-draft-v65-\(n).png")),NSRect(x:410,y:y+15,width:380,height:385)) }
title("RAW MESHY SOURCE — FRONT",12,215); drawFit(cropped(img("meshy-raw-front-v1.png")),NSRect(x:20,y:0,width:360,height:205)); board.unlockFocus(); save(board,"meshy-comparison-v65.png")
