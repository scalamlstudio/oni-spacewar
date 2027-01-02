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
let names=["idle","fly","dash","fire","hit","down"]
let frames=[12,24,24,12,12,24]
let board=NSImage(size:NSSize(width:800,height:2400));board.lockFocus();NSColor(white:0.88,alpha:1).setFill();NSRect(x:0,y:0,width:800,height:2400).fill()
for (i,n) in names.enumerated(){for (j,v) in ["rear","rearquarter"].enumerated(){let x=CGFloat(j*400);let y=CGFloat((5-i)*400);title("\(n.uppercased()) FRAME \(frames[i]) — \(v)",x+10,y+375);drawFit(cropped(img("meshy-v88-\(n)-\(v).png")),NSRect(x:x+10,y:y+10,width:380,height:350))}}
board.unlockFocus();save(board,"meshy-extremes-v88.png")
