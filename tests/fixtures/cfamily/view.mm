#import <Foundation/Foundation.h>
#import "View.h"
@class Other;
@protocol Delegate<NSObject>
@optional
-(void)view:(View*)view didSelect:(NSInteger)index;
@end
@interface View:NSObject<Delegate,NSCopying>{
  int count_;
}
@property(nonatomic,strong,readonly)NSString*name;
@property (copy) void (^block)(int);
+(instancetype)viewWithName:(NSString*)name count:(int)count;
@end
@implementation View
@synthesize name=_name;
-(id)initWithName:(NSString*)name anotherLongParameter:(NSDictionary<NSString*,id>*)parameters yetAnother:(int)value{
if(self=[super init]){_name=[name copy];}
return self;}
-(void)run{
[self performSelector:@selector(run:with:) withObject:@"a string" afterDelay:0.5 inModes:@[@"one",@"two"]];
NSDictionary*d=@{@"key":@1,@"other":@[@1,@2],@"last":@(3)};
dispatch_async(queue,^{[self done];});
[array enumerateObjectsUsingBlock:^(id object,NSUInteger index,BOOL*stop){if(index>2){*stop=YES;}}];
for(NSString*key in d){NSLog(@"%@",key);}
@try{[self a];}@catch(NSException*e){}@finally{}
@synchronized(self){count_++;}
@autoreleasepool{}
}
@end
