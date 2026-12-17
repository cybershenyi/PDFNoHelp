// swiftc -DIMAGE_EXPORT_TEST Images.swift ImagesTests.swift -o "$TMPDIR/test-images" && "$TMPDIR/test-images"
import AppKit
import PDFKit

@main struct ImagesTests {
  static func main() throws {
    let fm = FileManager.default
    let dir = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try fm.createDirectory(at: dir, withIntermediateDirectories: false)
    defer { try? fm.removeItem(at: dir) }

    // Synthetic scans only. A lossless round trip must keep both JPEG streams byte for byte.
    let photos = try [0, 1].map { index -> Photo in
      let ctx = CGContext(data: nil, width: 1800, height: 2600, bitsPerComponent: 8,
                          bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
                          bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
      ctx.setFillColor(CGColor(gray: 1, alpha: 1))
      ctx.fill(CGRect(x: 0, y: 0, width: 1800, height: 2600))
      ctx.setFillColor(CGColor(red: CGFloat(index), green: 0, blue: 0.3, alpha: 1))
      for y in stride(from: 80, through: 2400, by: 35) {
        ctx.fill(CGRect(x: 100, y: y, width: 1600, height: 3))
      }
      let jpg = NSBitmapImageRep(cgImage: ctx.makeImage()!).representation(
        using: .jpeg, properties: [.compressionFactor: 0.85])!
      let path = dir.appendingPathComponent("page-\(index).jpg")
      try jpg.write(to: path)
      return Photo(path)!
    }
    let originals = try photos.map { try Data(contentsOf: $0.url) }
    var options = Options()
    precondition(!options.ocr && !options.compact)
    func check(_ name: String, _ items: [Photo], _ count: Int) throws {
      let result = try exportFiles(items, options, dir.appendingPathComponent(name + ".pdf"))
      let data = try Data(contentsOf: result)
      let pdf = PDFDocument(data: data)!
      precondition(pdf.pageCount == count && (pdf.string ?? "").trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
      for jpg in originals {
        precondition((data.range(of: jpg) == nil) == options.compact)
      }
      print(name, count, data.count)
    }
    try check("original", photos, 2)
    var rotated = photos
    rotated[0].turns = 1
    options.perSheet = 2
    options.landscape = true
    try check("rotate-and-combine", rotated, 1)
    options.compact = true
    try check("compact", rotated, 1)
  }
}
