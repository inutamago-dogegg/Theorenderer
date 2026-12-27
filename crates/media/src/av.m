#import <AVFoundation/AVFoundation.h>
#import <dispatch/dispatch.h>

@interface TheoMovie : NSObject
@property(strong) AVAsset *asset;
@property(strong) AVAssetTrack *track;
@property(strong) AVAssetReader *reader;
@property(strong) AVAssetReaderTrackOutput *output;
@end
@implementation TheoMovie
@end

void *theo_open(const char *path, uint32_t *w, uint32_t *h, int *rotation,
                double *duration, double *fps) {
    @autoreleasepool {
        TheoMovie *m = [TheoMovie new];
        NSString *file = [NSString stringWithUTF8String:path];
        if (!file) return NULL;
        NSURL *url = [NSURL fileURLWithPath:file];
        m.asset = [AVURLAsset URLAssetWithURL:url options:@{AVURLAssetPreferPreciseDurationAndTimingKey:@YES}];
        m.track = [m.asset tracksWithMediaType:AVMediaTypeVideo].firstObject;
        if (!m.track) return NULL;
        CGAffineTransform t = m.track.preferredTransform;
        if (t.a*t.d - t.b*t.c <= 0) return NULL;
        int angle = lround(atan2(-t.b,t.a)*180/M_PI);
        if (angle%90) return NULL;
        *rotation = angle == -180 ? 180 : angle;
        *w = m.track.naturalSize.width;
        *h = m.track.naturalSize.height;
        *duration = CMTimeGetSeconds(m.track.timeRange.duration);
        *fps = m.track.nominalFrameRate;
        return (__bridge_retained void *)m;
    }
}

bool theo_seek(void *ptr, double t) {
    @autoreleasepool {
        TheoMovie *m = (__bridge TheoMovie *)ptr;
        [m.reader cancelReading];
        m.reader = [[AVAssetReader alloc] initWithAsset:m.asset error:nil];
        m.output = [[AVAssetReaderTrackOutput alloc] initWithTrack:m.track
            outputSettings:@{(id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_32BGRA)}];
        if (![m.reader canAddOutput:m.output]) return false;
        [m.reader addOutput:m.output];
        m.reader.timeRange = CMTimeRangeMake(CMTimeAdd(m.track.timeRange.start, CMTimeMakeWithSeconds(t,1000000)),kCMTimePositiveInfinity);
        return [m.reader startReading];
    }
}

int theo_read(void *ptr, uint8_t *dst, uint32_t w, uint32_t h, double *time) {
    @autoreleasepool {
        TheoMovie *m = (__bridge TheoMovie *)ptr;
        if (m.reader.status == AVAssetReaderStatusCompleted) return 0;
        CMSampleBufferRef sample = [m.output copyNextSampleBuffer];
        if (!sample) return m.reader.status == AVAssetReaderStatusCompleted ? 0 : -1;
        CVPixelBufferRef buf = CMSampleBufferGetImageBuffer(sample);
        int result = -1;
        if (buf && CVPixelBufferGetWidth(buf)==w && CVPixelBufferGetHeight(buf)==h &&
            CVPixelBufferGetPixelFormatType(buf)==kCVPixelFormatType_32BGRA &&
            !CVPixelBufferLockBaseAddress(buf,kCVPixelBufferLock_ReadOnly)) {
            *time = CMTimeGetSeconds(CMTimeSubtract(CMSampleBufferGetPresentationTimeStamp(sample), m.track.timeRange.start));
            for (size_t y=0;y<h;y++) {
                const uint8_t *row = (uint8_t *)CVPixelBufferGetBaseAddress(buf)+y*CVPixelBufferGetBytesPerRow(buf);
                for (size_t x=0;x<w;x++,row+=4,dst+=4) {
                    dst[0]=row[2]; dst[1]=row[1]; dst[2]=row[0]; dst[3]=row[3];
                }
            }
            CVPixelBufferUnlockBaseAddress(buf,kCVPixelBufferLock_ReadOnly);
            result = 1;
        }
        CFRelease(sample);
        return result;
    }
}
void theo_close(void *ptr) {
    @autoreleasepool {
        TheoMovie *m = (__bridge_transfer TheoMovie *)ptr;
        [m.reader cancelReading];
    }
}

@interface TheoOutput : NSObject
@property(strong) AVAssetWriter *writer;
@property(strong) AVAssetWriterInput *input;
@property(strong) AVAssetWriterInputPixelBufferAdaptor *pixels;
@end
@implementation TheoOutput
@end

void *theo_output(const char *path, int w, int h) {
 @autoreleasepool {
  TheoOutput *o = [TheoOutput new];
  NSURL *url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
  o.writer = [AVAssetWriter assetWriterWithURL:url fileType:AVFileTypeMPEG4 error:nil];
  o.input = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo outputSettings:
    @{AVVideoCodecKey: AVVideoCodecTypeH264, AVVideoWidthKey:@(w), AVVideoHeightKey:@(h)}];
  o.pixels = [AVAssetWriterInputPixelBufferAdaptor assetWriterInputPixelBufferAdaptorWithAssetWriterInput:o.input sourcePixelBufferAttributes:
    @{(id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_32BGRA),
      (id)kCVPixelBufferWidthKey:@(w),(id)kCVPixelBufferHeightKey:@(h)}];
  if (![o.writer canAddInput:o.input]) return NULL;
  [o.writer addInput:o.input];
  if (![o.writer startWriting]) return NULL;
  [o.writer startSessionAtSourceTime:kCMTimeZero];
  return (__bridge_retained void *)o;
 }
}
int theo_append(void *ptr, const uint8_t *src, int64_t index, int fps) {
 @autoreleasepool {
  TheoOutput *o = (__bridge TheoOutput *)ptr;
  for(int n=0; !o.input.readyForMoreMediaData; n++){
   if(n>=3000 || o.writer.status!=AVAssetWriterStatusWriting) return 0;
   [NSThread sleepForTimeInterval:0.01];
  }
  CVPixelBufferRef b = NULL;
  if(!o.pixels.pixelBufferPool || CVPixelBufferPoolCreatePixelBuffer(NULL,o.pixels.pixelBufferPool,&b)!=kCVReturnSuccess) return 0;
  if(CVPixelBufferLockBaseAddress(b,0)!=kCVReturnSuccess){CVPixelBufferRelease(b); return 0;}
  size_t row=4*CVPixelBufferGetWidth(b);
  for(size_t y=0;y<CVPixelBufferGetHeight(b);y++)
   memcpy((uint8_t*)CVPixelBufferGetBaseAddress(b)+y*CVPixelBufferGetBytesPerRow(b),src+y*row,row);
  CVPixelBufferUnlockBaseAddress(b,0);
  BOOL ok=[o.pixels appendPixelBuffer:b withPresentationTime:CMTimeMake(index,fps)];
  CVPixelBufferRelease(b);
  return ok;
 }
}
int theo_finish(void *ptr,int64_t count,int fps) {
 @autoreleasepool {
  TheoOutput *o = (__bridge_transfer TheoOutput *)ptr;
  if(!count){[o.writer cancelWriting];return 0;}
  [o.writer endSessionAtSourceTime:CMTimeMake(count,fps)];
  [o.input markAsFinished];
  dispatch_semaphore_t done=dispatch_semaphore_create(0);
  [o.writer finishWritingWithCompletionHandler:^{dispatch_semaphore_signal(done);}];
  dispatch_semaphore_wait(done,DISPATCH_TIME_FOREVER);
  return o.writer.status==AVAssetWriterStatusCompleted;
 }
}
