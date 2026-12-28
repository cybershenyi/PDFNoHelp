import AppKit
import ImageIO
import PDFKit
import SwiftUI
import UniformTypeIdentifiers
import Vision

struct Photo: Identifiable {
  let id = UUID()
  let url: URL
  var turns = 0
  let thumb: NSImage
  let bytes: Int64
  let direct: Bool
  init?(_ url: URL) {
    guard let cg = readImage(url, limit: 640) else { return nil }
    self.url = url
    bytes = Int64((try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0)
    direct = jpegCompatible(url)
    thumb = NSImage(cgImage: cg, size: NSSize(width: cg.width, height: cg.height))
  }
}

func readImage(_ url: URL, limit: Int) -> CGImage? {
  guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
  let options: [CFString: Any] = [
    kCGImageSourceCreateThumbnailFromImageAlways: true,
    kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceThumbnailMaxPixelSize: limit,
  ]
  return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
}

struct Options {
  var paper = 0
  var landscape = false
  var margin = 0
  var perSheet = 1
  var separate = false
  var ocr = false
  var watermark = ""
  var filter = 0
  var compact = false
  var sheet: CGSize {
    let size = [
      CGSize(width: 595.28, height: 841.89), CGSize(width: 419.53, height: 595.28),
      CGSize(width: 841.89, height: 1190.55), CGSize(width: 612, height: 792),
    ][paper]
    return landscape ? CGSize(width: size.height, height: size.width) : size
  }
  func cell(_ index: Int) -> CGRect {
    let inset = CGFloat(margin) * 72 / 25.4
    let cols = perSheet == 4 || (perSheet == 2 && landscape) ? 2 : 1
    let rows = perSheet / cols
    let w = (sheet.width - 2 * inset) / CGFloat(cols)
    let h = (sheet.height - 2 * inset) / CGFloat(rows)
    return CGRect(
      x: inset + CGFloat(index % cols) * w, y: inset + CGFloat(rows - 1 - index / cols) * h,
      width: w, height: h)
  }
}

struct ExportError: LocalizedError {
  var message: String
  var errorDescription: String? { message }
  init(_ s: String) { message = s }
}

// Keep the JPEG data provider attached until Core Graphics writes the PDF.
func jpegCompatible(_ url: URL) -> Bool {
  guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
        CGImageSourceGetType(source) as String? == UTType.jpeg.identifier,
        let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
        (info[kCGImagePropertyOrientation] as? Int ?? 1) == 1,
        let model = info[kCGImagePropertyColorModel] as? String,
        [kCGImagePropertyColorModelRGB as String, kCGImagePropertyColorModelGray as String].contains(model)
  else { return false }
  return true
}

func jpeg(_ provider: CGDataProvider?) -> CGImage? {
  guard let provider else { return nil }
  return CGImage(jpegDataProviderSource: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
}

func compactImage(_ image: CGImage) -> CGImage? {
  let data = NSMutableData()
  guard let out = CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil)
  else { return nil }
  CGImageDestinationAddImage(out, image, [kCGImageDestinationLossyCompressionQuality: 0.78] as CFDictionary)
  guard CGImageDestinationFinalize(out) else { return nil }
  return jpeg(CGDataProvider(data: data))
}

func renderPhoto(_ item: Photo, options: Options, rect: CGRect, context: CGContext) throws {
  let direct = !options.compact && options.filter == 0 && item.direct && jpegCompatible(item.url)
    ? jpeg(CGDataProvider(url: item.url as CFURL)) : nil
  guard var img = direct ?? readImage(item.url, limit: options.compact ? 2200 : 8192) else {
    throw ExportError("无法读取 " + item.url.lastPathComponent)
  }
  if options.filter != 0 {
    let input = CIImage(cgImage: img)
    let output = input.applyingFilter(
      "CIColorControls",
      parameters: [
        kCIInputSaturationKey: options.filter == 1 ? 0.0 : 1.0,
        kCIInputContrastKey: options.filter == 2 ? 1.3 : 1.0,
      ])
    if let result = CIContext().createCGImage(output, from: input.extent) { img = result }
  }
  if options.compact, let small = compactImage(img) { img = small }
  let swap = item.turns % 2 == 1
  let w = CGFloat(img.width)
  let h = CGFloat(img.height)
  let scale = min(rect.width / (swap ? h : w), rect.height / (swap ? w : h))
  context.saveGState()
  defer { context.restoreGState() }
  context.translateBy(x: rect.midX, y: rect.midY)
  context.rotate(by: -CGFloat(item.turns) * .pi / 2)
  let imageBox = CGRect(x: -w * scale / 2, y: -h * scale / 2, width: w * scale, height: h * scale)
  context.draw(img, in: imageBox)
  if options.ocr {
    let request = VNRecognizeTextRequest()
    request.recognitionLevel = .accurate
    request.recognitionLanguages = ["zh-Hans", "en-US"]
    try VNImageRequestHandler(cgImage: img, options: [:]).perform([request])
    for result in request.results ?? [] {
      guard let text = result.topCandidates(1).first?.string else { continue }
      let box = result.boundingBox
      let font = NSFont.systemFont(ofSize: max(1, box.height * imageBox.height * 0.85))
      let line = CTLineCreateWithAttributedString(
        NSAttributedString(string: text, attributes: [.font: font]))
      context.saveGState()
      context.setTextDrawingMode(.invisible)
      context.textMatrix = .identity
      context.translateBy(
        x: imageBox.minX + box.minX * imageBox.width, y: imageBox.minY + box.minY * imageBox.height)
      context.scaleBy(
        x: box.width * imageBox.width
          / max(1, CGFloat(CTLineGetTypographicBounds(line, nil, nil, nil))), y: 1)
      context.textPosition = .zero
      CTLineDraw(line, context)
      context.restoreGState()
    }
  }
}

func generate(_ photos: [Photo], _ opt: Options, _ file: URL) throws {
  var page = CGRect(origin: .zero, size: opt.sheet)
  guard let ctx = CGContext(file as CFURL, mediaBox: &page, nil) else {
    throw ExportError("无法创建 PDF")
  }
  defer { ctx.closePDF() }
  for start in stride(from: 0, to: photos.count, by: opt.perSheet) {
    ctx.beginPDFPage(nil)
    ctx.setFillColor(CGColor(gray: 1, alpha: 1))
    ctx.fill(page)
    for i in start..<min(start + opt.perSheet, photos.count) {
      try autoreleasepool {
        try renderPhoto(photos[i], options: opt, rect: opt.cell(i - start), context: ctx)
      }
    }
    if !opt.watermark.isEmpty {
      let line = CTLineCreateWithAttributedString(
        NSAttributedString(
          string: opt.watermark,
          attributes: [
            .font: NSFont.boldSystemFont(ofSize: 36),
            .foregroundColor: NSColor.systemRed.withAlphaComponent(0.28),
          ]))
      let len = CGFloat(CTLineGetTypographicBounds(line, nil, nil, nil))
      let scale = min(1, page.width * 0.83 / max(1, len))
      ctx.saveGState()
      ctx.translateBy(x: page.midX, y: page.midY)
      ctx.rotate(by: .pi / 6)
      ctx.scaleBy(x: scale, y: scale)
      ctx.textMatrix = .identity
      ctx.textPosition = CGPoint(x: -len / 2, y: 0)
      CTLineDraw(line, ctx)
      ctx.restoreGState()
    }
    ctx.endPDFPage()
  }
}

func exportFiles(_ photos: [Photo], _ opt: Options, _ dest: URL) throws -> URL {
  let fm = FileManager.default
  let parent = opt.separate ? dest : dest.deletingLastPathComponent()
  let temp = parent.appendingPathComponent(".pdfsolo-" + UUID().uuidString)
  try fm.createDirectory(at: temp, withIntermediateDirectories: false)
  defer { try? fm.removeItem(at: temp) }
  let count = (photos.count + opt.perSheet - 1) / opt.perSheet
  if opt.separate {
    for i in 0..<count {
      let subset = Array(photos[(i * opt.perSheet)..<min((i + 1) * opt.perSheet, photos.count)])
      let output = temp.appendingPathComponent(String(format: "第%03d页.pdf", i + 1))
      try generate(subset, opt, output)
      guard PDFDocument(url: output)?.pageCount == 1 else { throw ExportError("逐页导出校验失败") }
    }
    var folder = dest.appendingPathComponent("图片转 PDF")
    var i = 1
    while fm.fileExists(atPath: folder.path) {
      i += 1
      folder = dest.appendingPathComponent("图片转 PDF \(i)")
    }
    try fm.moveItem(at: temp, to: folder)
    return folder
  }
  let output = temp.appendingPathComponent("export.pdf")
  try generate(photos, opt, output)
  guard PDFDocument(url: output)?.pageCount == count else { throw ExportError("导出页数校验失败") }
  if fm.fileExists(atPath: dest.path) {
    _ = try fm.replaceItemAt(dest, withItemAt: output)
  } else {
    try fm.moveItem(at: output, to: dest)
  }
  return dest
}

final class Library: ObservableObject {
  @Published var items = [Photo]()
  @Published var working = false
  @Published var message = ""
  @Published var result: URL?
  func add(_ urls: [URL]) {
    guard !working else { return }
    result = nil
    working = true
    DispatchQueue.global(qos: .userInitiated).async {
      var files = [URL]()
      for url in urls {
        if url.hasDirectoryPath {
          let list =
            (try? FileManager.default.contentsOfDirectory(
              at: url, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles])) ?? []
          files += list.filter { !$0.hasDirectoryPath }.sorted {
            $0.lastPathComponent.localizedStandardCompare($1.lastPathComponent) == .orderedAscending
          }
        } else {
          files.append(url)
        }
      }
      let valid = files.compactMap { url in autoreleasepool { Photo(url) } }
      let skipped = files.count - valid.count
      DispatchQueue.main.async {
        self.items += valid
        self.message = skipped == 0 ? "" : "已跳过 \(skipped) 个不支持或无法读取的文件"
        self.working = false
      }
    }
  }
  func choose(_ folder: Bool) {
    let p = NSOpenPanel()
    p.canChooseDirectories = folder
    p.canChooseFiles = !folder
    p.allowsMultipleSelection = true
    if !folder { p.allowedContentTypes = [.image] }
    if p.runModal() == .OK { add(p.urls) }
  }
  func save(_ options: Options) {
    let dest: URL
    if options.separate {
      let p = NSOpenPanel()
      p.canChooseDirectories = true
      p.canChooseFiles = false
      p.prompt = "选择导出文件夹"
      guard p.runModal() == .OK, let url = p.url else { return }
      dest = url
    } else {
      let p = NSSavePanel()
      p.allowedContentTypes = [.pdf]
      p.nameFieldStringValue = "图片合并"
      guard p.runModal() == .OK, let url = p.url else { return }
      var normalized = url
      while normalized.lastPathComponent.lowercased().hasSuffix(".pdf.pdf") {
        normalized.deletePathExtension()
      }
      if normalized != url && FileManager.default.fileExists(atPath: normalized.path) {
        message = "已存在同名 PDF，请换个名称保存"
        return
      }
      dest = normalized
    }
    let photos = items
    working = true
    message = "正在生成 PDF…"
    result = nil
    DispatchQueue.global(qos: .userInitiated).async {
      let result = Result { try exportFiles(photos, options, dest) }
      DispatchQueue.main.async {
        self.working = false
        switch result {
        case .success(let url):
          self.result = url
          self.message = "导出完成"
        case .failure(let error): self.message = error.localizedDescription
        }
      }
    }
  }
}

struct Studio: View {
  @StateObject var library = Library()
  @State var options = Options()
  @State var hover = false
  @State var large: Photo?
  var pages: Int { (library.items.count + options.perSheet - 1) / options.perSheet }
  var addButtons: some View {
    HStack {
      Button("添加文件夹") { library.choose(true) }
      Button("添加图片") { library.choose(false) }.keyboardShortcut("o")
    }
  }
  var empty: some View {
    VStack(spacing: 18) {
      Image(systemName: "photo.on.rectangle.angled").font(.system(size: 50, weight: .light))
        .foregroundColor(.accentColor)
      Text("把图片或文件夹拖到这里").font(.title2.bold())
      Text("支持 PNG、JPEG、HEIC、BMP、GIF、TIFF 等格式").foregroundColor(.secondary)
      addButtons
    }.frame(maxWidth: .infinity, maxHeight: .infinity)
      .background(
        RoundedRectangle(cornerRadius: 16).strokeBorder(
          Color.secondary.opacity(0.4), style: StrokeStyle(lineWidth: 1, dash: [6, 6]))
      )
      .padding(24)
  }
  func card(_ photo: Photo, _ index: Int) -> some View {
    VStack(spacing: 8) {
      Button {
        large = photo
      } label: {
        Image(nsImage: photo.thumb).resizable().scaledToFit()
          .rotationEffect(.degrees(Double(photo.turns) * 90))
          .frame(width: 168, height: 168)
          .saturation(options.filter == 1 ? 0 : 1).contrast(options.filter == 2 ? 1.3 : 1)
          .frame(maxWidth: .infinity).background(Color.white)
      }.buttonStyle(PlainButtonStyle()).help("放大预览")
      Text("\(index+1)  " + photo.url.lastPathComponent).lineLimit(1).truncationMode(.middle)
      HStack(spacing: 17) {
        Button {
          library.items.swapAt(index, index - 1)
        } label: {
          Image(systemName: "arrow.left")
        }.disabled(index == 0).help("前移")
        Button {
          library.items.swapAt(index, index + 1)
        } label: {
          Image(systemName: "arrow.right")
        }.disabled(index + 1 >= library.items.count).help("后移")
        Button {
          library.items[index].turns = (photo.turns + 1) % 4
        } label: {
          Image(systemName: "rotate.right")
        }.help("顺时针旋转")
        Button {
          library.items.remove(at: index)
        } label: {
          Image(systemName: "trash")
        }.help("移除")
      }.buttonStyle(BorderlessButtonStyle())
    }.padding(12).background(
      RoundedRectangle(cornerRadius: 10).fill(Color(NSColor.controlBackgroundColor)))
  }
  var grid: some View {
    VStack(spacing: 0) {
      HStack {
        Text("\(library.items.count) 张 · \(pages) 页").font(.headline)
        Spacer()
        Menu("排序") {
          Button("按文件名") {
            library.items.sort {
              $0.url.lastPathComponent.localizedStandardCompare($1.url.lastPathComponent)
                == .orderedAscending
            }
          }
          Button("反转顺序") { library.items.reverse() }
        }.frame(width: 76)
        Button("清空") {
          library.items.removeAll()
          library.result = nil
          library.message = ""
        }
        addButtons
      }.padding(16)
      Divider()
      ScrollView {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 200), spacing: 14)], spacing: 14) {
          ForEach(Array(library.items.enumerated()), id: \.element.id) { index, item in
            card(item, index)
          }
        }.padding(16)
      }
    }
  }
  var settings: some View {
    VStack(alignment: .leading, spacing: 14) {
      HStack {
        Text("排版与输出").font(.title3.bold())
        Spacer()
        Button("重置") { options = Options() }.buttonStyle(LinkButtonStyle())
      }
      Divider()
      Picker("纸张", selection: $options.paper) {
        Text("A4").tag(0)
        Text("A5").tag(1)
        Text("A3").tag(2)
        Text("Letter").tag(3)
      }
      Picker("方向", selection: $options.landscape) {
        Text("纵向").tag(false)
        Text("横向").tag(true)
      }.pickerStyle(SegmentedPickerStyle())
      Picker("每页", selection: $options.perSheet) {
        ForEach([1, 2, 4], id: \.self) { n in Text("\(n) 张").tag(n) }
      }.pickerStyle(SegmentedPickerStyle())
      Picker("边距", selection: $options.margin) {
        ForEach([0, 5, 10, 15, 20], id: \.self) { m in Text(m == 0 ? "无边距" : "\(m) 毫米").tag(m) }
      }
      Picker("滤镜", selection: $options.filter) {
        Text("原图").tag(0)
        Text("灰度").tag(1)
        Text("增强对比度").tag(2)
      }
      TextField("文字水印（可选）", text: $options.watermark).textFieldStyle(RoundedBorderTextFieldStyle())
      Divider()
      Picker("导出方式", selection: $options.separate) {
        Text("合并为一个 PDF").tag(false)
        Text("逐页导出").tag(true)
      }.pickerStyle(RadioGroupPickerStyle())
      Divider()
      Picker("图片质量", selection: $options.compact) {
        Text("原图").tag(false)
        Text("压缩").tag(true)
      }.pickerStyle(SegmentedPickerStyle())
      if options.compact {
        Text("长边最多 2200 像素，适合发送和分享。").font(.caption).foregroundColor(.secondary)
      } else if !library.items.isEmpty && options.filter == 0 && !options.ocr && options.watermark.isEmpty && library.items.allSatisfy({ $0.direct }) {
        Text("预计约 " + ByteCountFormatter.string(fromByteCount: library.items.reduce(Int64(0)) { $0 + $1.bytes } + Int64(4096 + pages * 1024), countStyle: .file) + " · JPG 原图直嵌").font(.caption).foregroundColor(.secondary)
      } else {
        Text("兼容的 JPG 原图直接嵌入，避免二次压缩。").font(.caption).foregroundColor(.secondary)
      }
      Toggle("识别文字（本机 OCR）", isOn: $options.ocr)
      Spacer()
      Text(library.message).foregroundColor(.secondary).lineLimit(3)
      if let url = library.result {
        Button("在访达中显示") { NSWorkspace.shared.activateFileViewerSelecting([url]) }
      }
      Button {
        library.save(options)
      } label: {
        Text("导出 PDF").font(.headline).foregroundColor(.white).frame(maxWidth: .infinity).padding(
          10
        )
        .background(Color.accentColor).cornerRadius(8)
      }.buttonStyle(PlainButtonStyle()).disabled(library.items.isEmpty).opacity(
        library.items.isEmpty ? 0.4 : 1)
    }.padding(20).frame(width: 280).background(Color(NSColor.controlBackgroundColor))
  }
  func handleDrop(_ providers: [NSItemProvider]) -> Bool {
    guard !library.working else { return false }
    let group = DispatchGroup()
    var files = [Int: URL]()
    for (index, p) in providers.enumerated() {
      group.enter()
      p.loadItem(forTypeIdentifier: UTType.fileURL.identifier, options: nil) { value, _ in
        let url =
          (value as? URL)
          ?? (value as? Data).flatMap { URL(dataRepresentation: $0, relativeTo: nil) }
        DispatchQueue.main.async {
          files[index] = url
          group.leave()
        }
      }
    }
    group.notify(queue: .main) { library.add(files.keys.sorted().compactMap { files[$0] }) }
    return true
  }
  @State private var loadedFiles = false
  var body: some View {
    contentForImages.onAppear {
      if !loadedFiles && CommandLine.arguments.dropFirst().first == "--images" {
        loadedFiles = true
        library.add(serviceURLs)
      }
    }
  }
  var contentForImages: some View {
    HStack(spacing: 0) {
      ZStack {
        Color(NSColor.windowBackgroundColor)
        if library.items.isEmpty { empty } else { grid }
        if hover {
          RoundedRectangle(cornerRadius: 12).stroke(Color.accentColor, lineWidth: 3).padding(6)
        }
        if library.working {
          ProgressView().padding().background(Color(NSColor.windowBackgroundColor)).cornerRadius(10)
        }
      }.onDrop(of: [UTType.fileURL.identifier], isTargeted: $hover, perform: handleDrop)
      Divider()
      settings
    }.disabled(library.working).frame(
      minWidth: 860, idealWidth: 1040, minHeight: 620, idealHeight: 730
    )
    .sheet(item: $large) { item in
      VStack {
        Image(nsImage: item.thumb).resizable().scaledToFit().rotationEffect(
          .degrees(Double(item.turns) * 90)
        ).frame(width: 510, height: 510)
        Button("关闭预览") { large = nil }.keyboardShortcut(.cancelAction)
      }.padding(22)
    }
  }
}

final class Delegate: NSObject, NSApplicationDelegate {
  func applicationDidFinishLaunching(_ notification: Notification) {
    NSApp.setActivationPolicy(.regular)
    NSApp.activate(ignoringOtherApps: true)
  }
  func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

#if !IMAGE_EXPORT_TEST
@main struct ImagesApp: App {
  init() {
    if CommandLine.arguments.contains("--normalize-stamp") {
      let data = FileHandle.standardInput.readDataToEndOfFile()
      let opts: [CFString: Any] = [
        kCGImageSourceCreateThumbnailFromImageAlways: true,
        kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceThumbnailMaxPixelSize: 1024,
      ]
      guard let source = CGImageSourceCreateWithData(data as CFData, nil),
        let img = CGImageSourceCreateThumbnailAtIndex(source, 0, opts as CFDictionary),
        let png = NSBitmapImageRep(cgImage: img).representation(using: .png, properties: [:])
      else { exit(1) }
      FileHandle.standardOutput.write(png)
      exit(0)
    }
  }
  @NSApplicationDelegateAdaptor(Delegate.self) var delegate
  var body: some Scene {
    WindowGroup(CommandLine.arguments.dropFirst().first == "--compress" ? "压缩 PDF · PDF不求人" : "图片转 PDF · PDF不求人") {
      if CommandLine.arguments.dropFirst().first == "--compress" { CompressionView() }
      else { Studio() }
    }.commands { CommandGroup(replacing: .newItem) {} }
  }
}
#endif

private let serviceFilePrefix = "--file="
let serviceURLs = CommandLine.arguments.dropFirst(2).filter { $0.hasPrefix(serviceFilePrefix) }.map {URL(fileURLWithPath:String($0.dropFirst(serviceFilePrefix.count)))}
