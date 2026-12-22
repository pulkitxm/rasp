#include <cuda.h>
__global__ void kernel(float*__restrict__ out,const float*in,int n){
int i=blockIdx.x*blockDim.x+threadIdx.x;if(i<n)out[i]=in[i]*2.0f;}
__device__ __host__ inline int twice(int x){return x*2;}
void run(){kernel<<<blocks,threads>>>(out,in,n);}
