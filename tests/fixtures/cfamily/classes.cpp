#pragma once
#include <vector>
#include "b.hpp"
#include <map>
#include "a.hpp"
using std::vector;
using std::map;
namespace outer{namespace inner{
class Base;
template<typename T,class Allocator=std::allocator<T>>class Container:public Base,private virtual detail::Storage<T>{
public:
explicit Container(size_t size,const Allocator&allocator=Allocator()):Base(size),storage_(allocator),size_(size),capacity_(size*2){}
virtual ~Container()=default;
Container(const Container&)=delete;Container&operator=(Container&&other)noexcept;
T&operator[](size_t i){return data_[i];}
const T* data()const&noexcept{return data_;}
template<class...Args>void emplace(Args&&...args){new(data_+size_++)T(std::forward<Args>(args)...);}
operator bool()const{return size_!=0;}
friend bool operator==(const Container&a,const Container&b){return a.size_==b.size_&&std::equal(a.begin(),a.end(),b.begin());}
signals:
protected:
int a=1;long bb=2;
std::string ccc="three"; // comment
private:
T*data_;size_t size_,capacity_;
};
enum class Mode:unsigned char{Read=1,Write=2};
struct Empty{};
struct Point{int x,y;auto operator<=>(const Point&)const=default;};
}}
auto make()->std::unique_ptr<outer::inner::Container<int>>{return std::make_unique<outer::inner::Container<int>>(3);}
int x=a<b>::value,y=a<b,z=c>d;
std::map<std::string,std::vector<std::pair<int,std::function<void(int,const std::string&)>>>>registry;
void Container<int>::member(int first,int second,int third)const volatile&&noexcept(noexcept(first+second)){}
[[nodiscard]] [[deprecated("use the other one")]] static inline constexpr int compute(int value)noexcept{return value<<2|value>>3&~value;}
extern "C"{
int c_function(void);
}
namespace{
int hidden;
}
union Value{int i;float f;};
