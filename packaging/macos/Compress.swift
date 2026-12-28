import SwiftUI
import PDFKit
import UniformTypeIdentifiers

private let files = FileManager.default
private func bytes(_ u: URL) -> Int { (try? u.resourceValues(forKeys:[.fileSizeKey]).fileSize) ?? 0 }
private func sizeLabel(_ n:Int)->String { n>=1000000 ? String(format:"%.2f MB",Double(n)/1000000) : String(format:"%.2f KB",Double(n)/1000) }
private struct OptionsPDF: Equatable {
    var mode = 0, level = 1, ppi = 150, quality = 65
    var amount = "2", mb = true
    var target:Int? {
        guard mode==1, let n=Double(amount), n>0, n<1e8 else{return nil}
        return max(1,Int(n * (mb ? 1000000 : 1000)))
    }
    func compress(_ src:URL) throws -> Data {
        let tmp=files.temporaryDirectory.appendingPathComponent(UUID().uuidString+".pdf")
        defer {try? files.removeItem(at:tmp)}
        let res=mode==2 ? ppi : [240,150,96][level]
        let settings:[String:Any]=["compression":"jpeg","quality":mode==2 ? quality : [86,65,40][level],"downsample":true,"ppi":res,"above_ppi":res*5/4]
        var args:[String:Any]=["doc":1,"path":tmp.path,"color":settings,"gray":settings]
        if let t=target {args["target_bytes"]=t}
        let input=try JSONSerialization.data(withJSONObject:[["tool":"doc_open","args":["path":src.path]],["tool":"doc_optimize","args":args]])
        let job=Process(), pipe=Pipe()
        job.executableURL=URL(fileURLWithPath:CommandLine.arguments[0]).deletingLastPathComponent().appendingPathComponent("pdfcraft-cli")
        job.arguments=["run","--script","/dev/stdin","--report"]
        job.standardInput=pipe
        job.standardOutput=FileHandle.nullDevice
        try job.run()
        try pipe.fileHandleForWriting.write(contentsOf:input)
        try pipe.fileHandleForWriting.close()
        job.waitUntilExit()
        guard job.terminationStatus==0, let before=PDFDocument(url:src), !before.isLocked, before.pageCount>0,
              let after=PDFDocument(url:tmp),before.pageCount==after.pageCount else {throw CocoaError(.fileReadCorruptFile)}
        return try Data(contentsOf:bytes(tmp)<bytes(src) ? tmp : src)
    }
}
private struct PDFCanvas:NSViewRepresentable {
    let pdf:PDFView
    func makeNSView(context:Context)->PDFView { pdf }
    func updateNSView(_ view:PDFView,context:Context){}
}
private final class Compression: ObservableObject {
    @Published var urls=[URL](); @Published var index=0; @Published var opts=OptionsPDF(); @Published var original=false; @Published var overwrite=false; @Published var working=false
    @Published var result:Data?; @Published var folder:URL?; @Published var message=""; @Published var page="1"; @Published var report=""
    let pdf=PDFView(), queue=DispatchQueue(label:"PDFNoHelp.compression",qos:.userInitiated)
    var current:URL? {urls.indices.contains(index) ? urls[index] : nil}
    var generation=UUID(), pending:DispatchWorkItem?
    init(){
        pdf.displayMode = .singlePage
        pdf.autoScales=true
        urls=serviceURLs
        refresh()
    }
    func display(){
        let pos=Int(page) ?? 1, scale=pdf.scaleFactor, fit=pdf.autoScales
        pdf.document = original || result==nil ? current.flatMap{PDFDocument(url:$0)} : result.flatMap{PDFDocument(data:$0)}
        pdf.autoScales=fit
        if !fit {pdf.scaleFactor=scale}
        go(pos)
    }
    func go(_ n:Int){
        guard let doc=pdf.document,let p=doc.page(at:max(0,min(doc.pageCount,n)-1)) else{return}
        pdf.go(to:p)
        page=String(doc.index(for:p)+1)
    }
    func refresh(){
        pending?.cancel()
        generation=UUID()
        result=nil
        message=""
        display()
        guard let src=current else{return}
        guard opts.mode != 1 || opts.target != nil else {message="请填写有效的目标体积";return}
        let token=generation, options=opts
        message="正在本地生成预览…"
        let work=DispatchWorkItem { [weak self] in
            let data=try? options.compress(src)
            DispatchQueue.main.async {
                guard let self=self,self.generation==token else{return}
                self.result=data
                self.display()
                self.message=data==nil ? "预览失败，请检查文件权限或加密状态" : ((data?.count ?? 0) > (options.target ?? Int.max) ? "未达到目标体积" : "")
            }
        }
        pending=work
        queue.asyncAfter(deadline:.now()+0.35,execute:work)
    }
    func choose(_ directory:Bool=false){
        let panel=NSOpenPanel()
        panel.canChooseDirectories=directory
        panel.canChooseFiles = !directory
        panel.allowsMultipleSelection = !directory
        if !directory {panel.allowedContentTypes=[.pdf]}
        guard panel.runModal() == .OK else{return}
        if directory {folder=panel.url;return}
        for url in panel.urls where !urls.contains(url){urls.append(url)}
        index=urls.firstIndex(of:panel.urls[0]) ?? 0
        page="1"
        refresh()
    }
    func save(){
        if overwrite {
            let alert=NSAlert()
            alert.messageText="确认覆盖 \(urls.count) 份原文件？"
            alert.informativeText="此操作无法撤销，重新写入可能影响数字签名。"
            alert.addButton(withTitle:"取消")
            alert.addButton(withTitle:"覆盖")
            guard alert.runModal() == .alertSecondButtonReturn else{return}
        }
        working=true
        let list=urls, options=opts, replace=overwrite, dest=folder
        queue.async {
            var lines=[String]()
            for (i,url) in list.enumerated(){
                DispatchQueue.main.async { self.message="正在压缩 \(i+1) / \(list.count)" }
                do {
                    let src=try Data(contentsOf:url)
                    let data=try options.compress(url)
                    var out=url
                    if replace {
                        guard try Data(contentsOf:url)==src else{throw CocoaError(.fileWriteUnknown)}
                        if data.count<src.count {try data.write(to:url,options:.atomic)}
                    } else {
                        var i=1
                        repeat {
                            let suffix=i==1 ? "" : "-\(i)"
                            out=(dest ?? url.deletingLastPathComponent()).appendingPathComponent(url.deletingPathExtension().lastPathComponent+"-压缩"+suffix+".pdf")
                            i+=1
                        } while files.fileExists(atPath:out.path)
                        try data.write(to:out,options:.withoutOverwriting)
                    }
                    lines.append("\(out.lastPathComponent)  \(sizeLabel(src.count)) → \(sizeLabel(data.count))"+(data.count>(options.target ?? Int.max) ? " · 未达目标" : data.count>=src.count ? " · 已保留原大小" : ""))
                } catch {lines.append(url.lastPathComponent+" · 失败 "+error.localizedDescription)}
            }
            let summary=lines.joined(separator:"\n")
            DispatchQueue.main.async { self.working=false; self.message=""; self.report=summary; if replace {self.refresh()} }
        }
    }
}
struct CompressionView:View {
    @StateObject private var c=Compression()
    private var preview:some View {
        VStack(spacing:12){
            HStack {
                if let url=c.current {
                    Menu(url.lastPathComponent) {
                        ForEach(c.urls.indices,id:\.self){i in Button(c.urls[i].lastPathComponent){c.index=i;c.page="1";c.refresh()}}
                    }.fixedSize().frame(maxWidth:340,alignment:.leading).clipped()
                    Spacer()
                    Button("移出文件"){c.urls.remove(at:c.index);c.index=max(0,c.index-1);c.page="1";c.refresh()}
                }
                Button("＋ 添加 PDF（\(c.urls.count)）"){c.choose()}
            }
            ZStack{
                PDFCanvas(pdf:c.pdf)
                if c.current==nil {Button("选择一份或多份 PDF"){c.choose()}.padding()}
            }
            HStack {
                Button("‹"){c.go((Int(c.page) ?? 1)-1)}
                TextField("",text:$c.page,onCommit:{c.go(Int(c.page) ?? 1)}).frame(width:46)
                Text("/  \(c.pdf.document?.pageCount ?? 0)")
                Button("›"){c.go((Int(c.page) ?? 1)+1)}
                Divider().frame(height:16)
                Button("−"){c.pdf.zoomOut(nil)}
                Button("＋"){c.pdf.zoomIn(nil)}
                Button("适合页面"){c.pdf.autoScales=true}
                Toggle("对比原文件",isOn:$c.original).onChange(of:c.original){_ in c.display()}
            }.disabled(c.current==nil)
        }.padding(16)
    }
    var body:some View {
        HStack(spacing:0){
            preview
            Divider()
            VStack(alignment:.leading,spacing:16){
                Text("压缩方式").font(.headline)
                Picker("",selection:$c.opts.mode){
                    Text("按品质压缩").tag(0)
                    Text("按体积压缩").tag(1)
                    Text("自定义压缩").tag(2)
                }.pickerStyle(RadioGroupPickerStyle()).labelsHidden()
                if c.opts.mode==0 {
                    Picker("",selection:$c.opts.level){Text("高品质").tag(0);Text("中品质").tag(1);Text("小体积").tag(2)}.labelsHidden().pickerStyle(SegmentedPickerStyle())
                } else if c.opts.mode==1 {
                    HStack{TextField("目标大小",text:$c.opts.amount);Picker("",selection:$c.opts.mb){Text("MB").tag(true);Text("KB").tag(false)}.labelsHidden().frame(width:80)}
                } else {
                    Stepper("分辨率   \(c.opts.ppi) PPI",value:$c.opts.ppi,in:72...600,step:6)
                    Stepper("图像质量   \(c.opts.quality)%",value:$c.opts.quality,in:5...100,step:5)
                }
                if let url=c.current,let data=c.result {
                    let old=bytes(url)
                    Text("\(sizeLabel(old)) → \(sizeLabel(data.count))   ↓ \(max(0,Int((Double(old-data.count)*100/Double(max(1,old))).rounded())))%").font(.headline).padding(12).frame(maxWidth:.infinity).background(Color.accentColor.opacity(0.1)).cornerRadius(8)
                }
                Text(c.message).foregroundColor(.secondary)
                Spacer()
                Divider()
                Text("保存方式").font(.headline)
                Picker("",selection:$c.overwrite){Text("另存为副本").tag(false);Text("覆盖原文件").tag(true)}.labelsHidden().pickerStyle(SegmentedPickerStyle())
                if !c.overwrite {
                    Menu(c.folder?.path ?? "与原文件相同目录"){Button("与原文件相同目录"){c.folder=nil};Button("选择输出目录…"){c.choose(true)}}
                }
                Button(action:{c.save()}){
                    Text("开始压缩").bold().foregroundColor(.white).frame(maxWidth:.infinity).padding(12).background(Color.accentColor).cornerRadius(8)
                }.buttonStyle(PlainButtonStyle()).disabled(c.urls.isEmpty || (c.opts.mode==1 && c.opts.target==nil)).opacity(c.urls.isEmpty ? 0.5:1)
            }.padding(22).frame(width:305)
        }.disabled(c.working).frame(minWidth:880,minHeight:570)
        .onChange(of:c.opts){_ in c.refresh()}
        .onReceive(NotificationCenter.default.publisher(for:.PDFViewPageChanged,object:c.pdf)){_ in
            if let p=c.pdf.currentPage,let d=c.pdf.document {let index=d.index(for:p); if index<d.pageCount {c.page=String(index+1)}}
        }
        .alert(isPresented:Binding(get:{!c.report.isEmpty},set:{if !$0 {c.report=""}})){Alert(title:Text("处理结果"),message:Text(c.report),dismissButton:.default(Text("好")))}
    }
}
