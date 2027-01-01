#import <AppKit/AppKit.h>

// A child window can raise its parent on first click. Keep this panel independent.
@interface PDFReceiptPanel : NSPanel
@end
@implementation PDFReceiptPanel
- (BOOL)canBecomeKeyWindow { return NO; }
- (BOOL)canBecomeMainWindow { return NO; }
@end

static PDFReceiptPanel *receipt;
@interface PDFReceipt : NSView <NSDraggingSource>
@property(weak) NSWindow *owner;
@property NSURL *file;
@property(copy) NSString *sizeLabel;
@property NSImage *preview;
@property NSTimer *timer;
@property BOOL dark, zh, pressed, dragging;
@property NSPoint origin;
@property double deadline;
@end

@implementation PDFReceipt
- (BOOL)isFlipped { return YES; }
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (BOOL)needsPanelToBecomeKey { return NO; }
- (BOOL)shouldDelayWindowOrderingForEvent:(NSEvent *)event { return YES; }
- (NSRect)closeBox { return NSMakeRect(NSWidth(self.bounds)-30, 2, 28, 28); }
- (void)dismiss {
    [self.timer invalidate];
    self.timer = nil;
    if (receipt.contentView == self) {
        [receipt orderOut:nil];
        receipt = nil;
    }
}
- (void)resetCountdown { self.deadline = NSProcessInfo.processInfo.systemUptime + 10; }
- (void)tick:(NSTimer *)timer {
    if (self.dragging) return;
    NSWindow *owner = self.owner;
    if (!owner.visible || owner.miniaturized || NSApp.hidden) { [self dismiss]; return; }
    NSRect bounds = [owner convertRectToScreen:owner.contentLayoutRect];
    NSPoint corner = NSMakePoint(NSMaxX(bounds)-NSWidth(self.bounds)-18, NSMaxY(bounds)-96);
    if (!NSEqualPoints(corner, NSMakePoint(NSMinX(self.window.frame), NSMaxY(self.window.frame))))
        [self.window setFrameTopLeftPoint:corner];
    if (self.pressed || NSPointInRect(NSEvent.mouseLocation, self.window.frame)) [self resetCountdown];
    else if (NSProcessInfo.processInfo.systemUptime >= self.deadline) [self dismiss];
}
- (void)drawRect:(NSRect)rect {
    NSBezierPath *card = [NSBezierPath bezierPathWithRoundedRect:NSInsetRect(self.bounds, 1, 1) xRadius:14 yRadius:14];
    [[NSColor colorWithWhite:self.dark ? 0.15 : 1 alpha:1] setFill];
    [card fill];
    [[NSColor colorWithWhite:self.dark ? 0.34 : 0.84 alpha:1] setStroke];
    [card stroke];
    NSColor *ink = self.dark ? NSColor.whiteColor : NSColor.blackColor;
    NSColor *blue = self.dark ? [NSColor colorWithRed:.38 green:.72 blue:1 alpha:1] : [NSColor colorWithRed:0 green:.34 blue:.82 alpha:1];
    NSMutableParagraphStyle *style = [NSMutableParagraphStyle new];
    style.alignment = NSTextAlignmentCenter;
    style.lineBreakMode = NSLineBreakByTruncatingMiddle;
    void (^label)(NSString *,NSRect,CGFloat,NSColor *) = ^(NSString *s, NSRect box, CGFloat size, NSColor *color) {
        [s drawInRect:box withAttributes:@{NSFontAttributeName:[NSFont systemFontOfSize:size weight:NSFontWeightMedium],
            NSForegroundColorAttributeName:color, NSParagraphStyleAttributeName:style}];
    };
    label(self.zh ? @"已快速导出" : @"Exported", NSMakeRect(25,10,150,21),13,ink);
    label(@"×",self.closeBox,19,ink);
    NSSize size = self.preview.size;
    CGFloat scale = MIN(166/MAX(1,size.width),168/MAX(1,size.height));
    NSRect page = NSMakeRect(100-size.width*scale/2,119-size.height*scale/2,size.width*scale,size.height*scale);
    [NSColor.whiteColor setFill]; NSRectFill(page);
    [self.preview drawInRect:page fromRect:NSZeroRect operation:NSCompositingOperationSourceOver fraction:1 respectFlipped:YES hints:nil];
    [[NSColor colorWithWhite:.5 alpha:.3] setStroke]; NSFrameRect(page);
    label(self.file.lastPathComponent,NSMakeRect(10,211,180,21),13,ink);
    NSString *hint = self.zh ? @"按住拖出 PDF" : @"Drag to share";
    if (self.sizeLabel) hint = [NSString stringWithFormat:@"%@  ·  %@",self.sizeLabel,hint];
    label(hint,NSMakeRect(5,233,190,20),12,blue);
}
- (void)reveal:(id)sender {
    if ([self.file checkResourceIsReachableAndReturnError:nil]) {
        [NSWorkspace.sharedWorkspace activateFileViewerSelectingURLs:@[self.file]];
        [self dismiss];
    } else {
        [sender setTitle:self.zh ? @"文件已移动或删除" : @"File no longer here"];
        [sender setEnabled:NO];
    }
}
- (void)mouseDown:(NSEvent *)event {
    [NSApp preventWindowOrdering];
    self.origin = event.locationInWindow;
    if (NSPointInRect([self convertPoint:self.origin fromView:nil],self.closeBox)) { [self dismiss]; return; }
    self.pressed = YES;
}
- (void)mouseUp:(NSEvent *)event { self.pressed = NO; [self resetCountdown]; }
- (void)mouseDragged:(NSEvent *)event {
    NSPoint p = event.locationInWindow;
    if (!self.pressed || self.dragging || hypot(p.x-self.origin.x,p.y-self.origin.y)<4) return;
    [NSApp preventWindowOrdering];
    if (![self.file checkResourceIsReachableAndReturnError:nil]) { [self dismiss]; return; }
    NSDraggingItem *item = [[NSDraggingItem alloc] initWithPasteboardWriter:self.file];
    NSPoint at = [self convertPoint:p fromView:nil];
    NSSize size = self.preview.size;
    CGFloat scale = 86/MAX(1,MAX(size.width,size.height));
    [item setDraggingFrame:NSMakeRect(at.x-12,at.y-12,size.width*scale,size.height*scale) contents:self.preview];
    self.dragging = YES;
    self.pressed = NO;
    [self beginDraggingSessionWithItems:@[item] event:event source:self];
}
- (NSDragOperation)draggingSession:(NSDraggingSession *)s sourceOperationMaskForDraggingContext:(NSDraggingContext)c {
    return c == NSDraggingContextOutsideApplication ? NSDragOperationCopy : NSDragOperationNone;
}
- (void)draggingSession:(NSDraggingSession *)s endedAtPoint:(NSPoint)p operation:(NSDragOperation)op {
    self.dragging = NO;
    if (op == NSDragOperationNone) [self resetCountdown]; else [self dismiss];
}
@end

bool pdf_show_export(const char *path, const unsigned char *pixels, size_t w, size_t h, bool dark, bool zh) {
    if (!NSThread.isMainThread) return false;
    NSWindow *owner = NSApp.keyWindow ?: NSApp.mainWindow;
    PDFReceipt *previous = (PDFReceipt *)receipt.contentView;
    if (!owner || previous.dragging) return false;
    [previous dismiss];
    PDFReceipt *view = [[PDFReceipt alloc] initWithFrame:NSMakeRect(0,0,200,298)];
    view.owner = owner;
    view.file = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
    NSNumber *bytes = nil;
    if ([view.file getResourceValue:&bytes forKey:NSURLFileSizeKey error:nil] && bytes)
        view.sizeLabel = [NSByteCountFormatter stringFromByteCount:bytes.longLongValue countStyle:NSByteCountFormatterCountStyleFile];
    NSButton *show = [NSButton buttonWithTitle:zh ? @"在访达中显示" : @"Show in Finder" target:view action:@selector(reveal:)];
    show.frame = NSMakeRect(16,255,168,34);
    show.appearance = [NSAppearance appearanceNamed:dark ? NSAppearanceNameDarkAqua : NSAppearanceNameAqua];
    [view addSubview:show];
    view.dark = dark;
    view.zh = zh;
    if (pixels) {
        NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL pixelsWide:w pixelsHigh:h
            bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace
            bitmapFormat:0 bytesPerRow:w*4 bitsPerPixel:32];
        if (rep.bitmapData) {
            memcpy(rep.bitmapData,pixels,w*h*4);
            view.preview = [[NSImage alloc] initWithSize:NSMakeSize(w,h)];
            [view.preview addRepresentation:rep];
        }
    }
    if (!view.preview) view.preview = [NSWorkspace.sharedWorkspace iconForFile:view.file.path];
    receipt = [[PDFReceiptPanel alloc] initWithContentRect:view.bounds
        styleMask:NSWindowStyleMaskBorderless|NSWindowStyleMaskNonactivatingPanel backing:NSBackingStoreBuffered defer:NO];
    receipt.releasedWhenClosed = NO;
    receipt.hidesOnDeactivate = NO;
    receipt.becomesKeyOnlyIfNeeded = YES;
    receipt.excludedFromWindowsMenu = YES;
    receipt.movable = NO;
    receipt.opaque = NO;
    receipt.backgroundColor = NSColor.clearColor;
    receipt.hasShadow = YES;
    receipt.level = owner.level;
    receipt.collectionBehavior = NSWindowCollectionBehaviorFullScreenAuxiliary;
    receipt.contentView = view;
    [view resetCountdown];
    [view tick:nil];
    if (!receipt) return false;
    [receipt orderWindow:NSWindowAbove relativeTo:owner.windowNumber];
    view.timer = [NSTimer scheduledTimerWithTimeInterval:.12 target:view selector:@selector(tick:) userInfo:nil repeats:YES];
    return true;
}

@interface PDFFileServices : NSObject
@end
@implementation PDFFileServices
- (void)launch:(NSString *)mode pasteboard:(NSPasteboard *)pb error:(NSString **)error {
    NSArray *urls = [pb readObjectsForClasses:@[NSURL.class] options:@{NSPasteboardURLReadingFileURLsOnlyKey:@YES}];
    NSArray *paths = urls.count ? [urls valueForKey:@"path"] : [pb propertyListForType:@"NSFilenamesPboardType"];
    if (!paths.count) { if(error) *error=@"没有选中文件"; return; }
    NSTask *job = [NSTask new];
    job.executableURL = [[NSBundle.mainBundle.executableURL URLByDeletingLastPathComponent] URLByAppendingPathComponent:@"PDFSoloImages"];
    NSMutableArray *args = [NSMutableArray arrayWithObject:mode];
    for (NSString *path in paths) [args addObject:[@"--file=" stringByAppendingString:path]];
    job.arguments = args;
    NSError *err=nil;
    if (![job launchAndReturnError:&err] && error) *error = err.localizedDescription;
}
- (void)pdfImages:(NSPasteboard *)pb userData:(NSString *)data error:(NSString **)error {
    [self launch:@"--images" pasteboard:pb error:error];
}
- (void)pdfCompress:(NSPasteboard *)pb userData:(NSString *)data error:(NSString **)error {
    [self launch:@"--compress" pasteboard:pb error:error];
}
@end

void pdf_services(void) {
    static PDFFileServices *provider;
    if (!NSThread.isMainThread || provider) return;
    provider = [PDFFileServices new];
    NSApp.servicesProvider = provider;
    NSUpdateDynamicServices();
}
