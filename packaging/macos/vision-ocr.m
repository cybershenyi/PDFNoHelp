// Local Chinese + English OCR. The Rust side supplies one private raster, limits the
// subprocess time/output and reads the same top-left pixel TSV as the Tesseract adapter.
#import <Vision/Vision.h>
#import <ImageIO/ImageIO.h>
int main(int argc, const char *argv[]) {
    @autoreleasepool {
        if (argc != 6 || strcmp(argv[2], "stdout") || strcmp(argv[3], "-l") ||
            strcmp(argv[4], "chi_sim") || strcmp(argv[5], "tsv")) return 2;
        NSURL *url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:argv[1]]];
        CGImageSourceRef source = CGImageSourceCreateWithURL((__bridge CFURLRef)url, NULL);
        if (!source) return 3;
        CGImageRef image = CGImageSourceCreateImageAtIndex(source, 0, NULL);
        CFRelease(source);
        if (!image) return 4;
        double w = CGImageGetWidth(image), h = CGImageGetHeight(image);
        VNRecognizeTextRequest *request = [VNRecognizeTextRequest new];
        request.recognitionLevel = VNRequestTextRecognitionLevelAccurate;
        request.recognitionLanguages = @[@"zh-Hans", @"en-US"];
        request.usesLanguageCorrection = YES;
        request.minimumTextHeight = 0.004;
        VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithCGImage:image options:@{}];
        CGImageRelease(image);
        NSError *error = nil;
        if (![handler performRequests:@[request] error:&error]) {
            fprintf(stderr, "macOS 文字识别失败：%s\n", error.localizedDescription.UTF8String);
            return 5;
        }
        int line = 0;
        for (VNRecognizedTextObservation *observation in request.results) {
            VNRecognizedText *best = [observation topCandidates:1].firstObject;
            NSString *text = [[best.string componentsSeparatedByCharactersInSet:NSCharacterSet.controlCharacterSet] componentsJoinedByString:@" "];
            CGRect b = CGRectIntersection(observation.boundingBox, CGRectMake(0,0,1,1));
            if (!text.length || CGRectIsEmpty(b)) continue;
            printf("5\t1\t1\t1\t%d\t1\t%.2f\t%.2f\t%.2f\t%.2f\t%.2f\t%s\n",
                ++line, b.origin.x*w, (1-CGRectGetMaxY(b))*h, b.size.width*w, b.size.height*h, best.confidence*100, text.UTF8String);
        }
        return 0;
    }
}
