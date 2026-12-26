// Keeps values.
#import <Foundation/Foundation.h>
#import "Store.h"
#include <vector>

#define TWICE(value) \
  ((value) * 2)

@protocol Shape <NSObject>
@optional
- (void)draw:(CGRect)rect with:(nullable NSString *)name;
@end

@interface Store<Key> : NSObject <Shape> {
  std::vector<int> _values;
}
@property(nonatomic, copy, readonly) NSString *name; // the name
+ (instancetype)storeWithName:(NSString *)name count:(NSUInteger)count;
@end

@implementation Store
@synthesize name = _name;

+ (instancetype)storeWithName:(NSString *)name count:(NSUInteger)count {
  Store *store = [[self alloc] init];
  NSArray *all = @[ @"one", @2, @(count) ];
  NSDictionary *map = @{@"a" : @YES, @"b" : all};
  [all enumerateObjectsUsingBlock:^(id value, NSUInteger index, BOOL *stop) {
    if (index > 1 && value != nil) {
      *stop = YES;
    } else {
      NSLog(@"%@ %lu", map[@"a"], (unsigned long)index);
    }
  }];
  @try {
    [store performSelector:@selector(draw:with:) withObject:nil];
  } @catch (NSException *error) {
    @throw;
  } @finally {
    /* nothing */
  }
  for (NSString *key in map) {
    @autoreleasepool {
      auto add = [&store, count](int a) -> int { return a + TWICE(count); };
      switch (add(1)) {
      case 1:
        break;
      default:
        continue;
      }
    }
  }
  return store;
}

#pragma mark - Shape
#if DEBUG
- (void)draw:(CGRect)rect with:(NSString *)name {}
#endif
@end
