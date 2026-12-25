/* a header
   on two lines */
#include <stdlib.h>
#include "zeta.h"
#include "alpha.h"
#include <stdio.h>

#define MAX(a,b) ((a)>(b)?(a):(b))
#define SWAP(type,left,right) do { type temporary=left; left=right; \
   right = temporary; } while(0)
#if defined(A)&&!defined(B)
#  define DEPTH 3
#   if DEPTH>2
#define DEEP
#   endif
#else
# define DEPTH 1
#endif

typedef struct node{int value;struct node*next;unsigned flags:3;unsigned rest : 29;}node_t;
enum color{RED,GREEN=2,/* why */BLUE};
static const char*const names[]={"red","green","blue"};
static const int table[][3]={{1,20,300},{4000,5,60},{7,800,9}};
struct options defaults={.width=80,.height=24,.name="terminal",.handler=on_event,};

int   add(int a,int b);   // trailing
int longer_name(int a, int b); // another
extern void very_long_function_name_for_wrapping(const struct options *options, int first_argument, int second_argument);

int main(int argc,char**argv){
  int i=0,*p=&i; long total  = 0;
  for(i=0;i<argc;++i){ if(argv[i][0]=='-') continue; else if(!strcmp(argv[i],"x")){total+=i;}else total-=*p; }
  while(total>0)total--;
  do{total++;}while(total<10);
  switch(total){case 1:return 1;case 2:case 3:{total=4;break;}default:goto out;}
  if (some_condition_that_is_long && another_condition_that_is_long || a_third_condition_that_is_long && the_last_one) { call_a_function("a string that is long enough to need breaking when the column limit is small", total, i, *p); }


out:
  free((void*)p);
  return total?MAX(i,total):sizeof(node_t)*2+(int)total;
}

static int
old_style(a, b)
int a; int b;
{ return a+b; }
