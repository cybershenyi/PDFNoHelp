import AppKit
let args=CommandLine.arguments
let base=NSImage(contentsOfFile:args[1])!
let dir=URL(fileURLWithPath:args[2])
try FileManager.default.createDirectory(at:dir,withIntermediateDirectories:true)
for n in [16,32,128,256,512] {
    for scale in [1,2] {
        let pixels=n*scale, s=CGFloat(pixels)
        let bitmap=NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:pixels,pixelsHigh:pixels,bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current=NSGraphicsContext(bitmapImageRep:bitmap)
        base.draw(in:NSRect(x:0,y:0,width:s,height:s))
        let w=ceil(s*(pixels<=32 ? 0.94:0.69)), h=ceil(w*0.42)
        let box=NSRect(x:s-w,y:0,width:w,height:h)
        NSColor(srgbRed:0.02,green:0.22,blue:0.68,alpha:1).setFill()
        NSBezierPath(roundedRect:box,xRadius:h/4,yRadius:h/4).fill()
        let text=NSAttributedString(string:"BETA",attributes:[.foregroundColor:NSColor.white,.font:NSFont.systemFont(ofSize:w*0.32,weight:.heavy)])
        text.draw(at:NSPoint(x:box.midX-text.size().width/2,y:box.midY-text.size().height/2))
        NSGraphicsContext.restoreGraphicsState()
        try bitmap.representation(using:.png,properties:[:])!.write(to:dir.appendingPathComponent("icon_\(n)x\(n)"+(scale==2 ? "@2x":"")+".png"))
    }
}
