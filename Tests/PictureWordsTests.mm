#import <XCTest/XCTest.h>
#import <CoreText/CoreText.h>
#import "../Engine/Apple/PictureWords.h"
#include <sys/sysctl.h>
#include <vector>

/// Picture subtitles become text where only Apple's player can show them.
@interface PictureWordsTests : XCTestCase
@end

namespace {
void put(NSMutableData *to,uint32_t value,int bytes) { while (bytes--) { const uint8_t b=(uint8_t)(value>>8*bytes); [to appendBytes:&b length:1]; } }
void segment(NSMutableData *to,int type,NSData *body) { put(to,(uint32_t)type,1); put(to,(uint32_t)body.length,2); [to appendData:body]; }

/// One packet of a Blu-ray subtitle as an MKV has it, with a line of text in white, or with nothing.
NSData *Disc(NSString *text,int y) {
    const int w=900, h=70;
    NSMutableData *composition=[NSMutableData data], *window=[NSMutableData data], *palette=[NSMutableData data], *object=[NSMutableData data], *all=[NSMutableData data];
    put(composition,1920,2); put(composition,1080,2); put(composition,0x10,1); put(composition,0,2); put(composition,0x80,1); put(composition,0,2); put(composition,text ? 1 : 0,1);
    if (text) { put(composition,0,3); put(composition,0,1); put(composition,510,2); put(composition,(uint32_t)y,2); }
    put(window,1,1); put(window,0,1); put(window,510,2); put(window,(uint32_t)y,2); put(window,w,2); put(window,h,2);
    segment(all,0x16,composition);
    segment(all,0x17,window);
    if (text) {
        std::vector<uint8_t> dots((size_t)w*h);
        CGColorSpaceRef gray=CGColorSpaceCreateDeviceGray();
        CGContextRef draw=CGBitmapContextCreate(dots.data(),(size_t)w,(size_t)h,8,(size_t)w,gray,(CGBitmapInfo)kCGImageAlphaNone);
        CTFontRef font=CTFontCreateWithName(CFSTR("Helvetica"),48,NULL);
        CGColorRef white=CGColorCreateGenericGray(1,1);
        NSAttributedString *line=[[NSAttributedString alloc] initWithString:text attributes:@{(id)kCTFontAttributeName:(__bridge id)font,(id)kCTForegroundColorAttributeName:(__bridge id)white}];
        CTLineRef set=CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)line);
        CGContextSetTextPosition(draw,10,18);
        CTLineDraw(set,draw);
        CFRelease(set); CFRelease(font); CGColorRelease(white); CGContextRelease(draw); CGColorSpaceRelease(gray);
        put(palette,0,2); put(palette,0x01EB8080,4); put(palette,0xFF,1);
        NSMutableData *runs=[NSMutableData data];
        for (int row=0;row<h;row++) {
            for (int x=0;x<w;) {
                if (dots[(size_t)(row*w+x)]>127) { put(runs,1,1); x++; continue; }
                int run=0;
                while (x+run<w && run<63 && dots[(size_t)(row*w+x+run)]<=127) run++;
                put(runs,0,1); put(runs,(uint32_t)run,1);
                x+=run;
            }
            put(runs,0,2);
        }
        put(object,0,3); put(object,0xC0,1); put(object,(uint32_t)runs.length+4,3); put(object,w,2); put(object,h,2);
        [object appendData:runs];
        segment(all,0x14,palette);
        segment(all,0x15,object);
    }
    segment(all,0x80,NSData.data);
    return all;
}
}

@implementation PictureWordsTests

- (void)testPicturesAreReadAsText {
    PictureWords *words=[[PictureWords alloc] initWithCodec:@"S_HDMV/PGS" setup:NSData.data language:@"eng"];
    // The first time after an update of the system this can take minutes.
    XCTestExpectation *ready=[self expectationWithDescription:@"ready"];
    __block BOOL works=NO;
    const NSTimeInterval began=NSProcessInfo.processInfo.systemUptime;
    [words prepare:^(BOOL could) { works=could; [ready fulfill]; }];
    [self waitForExpectations:@[ready] timeout:240];
    NSLog(@"Vision was ready after %.1f s",NSProcessInfo.processInfo.systemUptime-began);
    int guest=0;
    size_t size=sizeof guest;
    sysctlbyname("kern.hv_vmm_present",&guest,&size,NULL,0);
    XCTSkipIf(!works && guest,@"Vision can't read anything on this virtual Mac");
    XCTAssertTrue(works);
    // The first one still shows from before.
    const std::vector<PicturePacket> packets{{Disc(@"Where are you going?",930),1000,-1},{Disc(nil,930),12000,-1},{Disc(@"The next morning",60),14000,-1}};
    NSMutableArray<NSString *> *all=[NSMutableArray array];
    BOOL (^give)(NSString *,int64_t,int64_t)=^BOOL(NSString *text,int64_t start,int64_t length) {
        [all addObject:[NSString stringWithFormat:@"%lld %lld %@",(long long)start,(long long)length,text]];
        return YES;
    };
    XCTAssertTrue([words read:packets from:10000 to:20000 give:give]);
    XCTAssertEqualObjects(all,(@[@"10000 2000 Where are you going?",@"14000 6000 {\\an8}The next morning"]));
    // Whoever has gone away gets no more.
    XCTAssertFalse([words read:packets from:10000 to:20000 give:^BOOL(NSString *,int64_t,int64_t) { return NO; }]);
}

- (void)testOnlyLanguagesThatCanBeRead {
    for (NSString *each in @[@"eng",@"ger",@"deu",@"fre",@"fr",@"chi",@"spa",@"jpn"]) XCTAssertTrue([PictureWords reads:@"S_HDMV/PGS" in:each],@"%@",each);
    XCTAssertTrue([PictureWords reads:@"S_VOBSUB" in:@"pt-BR"]);
    XCTAssertTrue([PictureWords reads:@"S_HDMV/PGS" in:@"und"]);
    XCTAssertFalse([PictureWords reads:@"S_HDMV/PGS" in:@"gre"]);
    XCTAssertFalse([PictureWords reads:@"S_TEXT/UTF8" in:@"eng"]);
}
@end
