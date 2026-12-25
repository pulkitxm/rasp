template<typename T>concept Addable=requires(T a,T b){{a+b}->std::convertible_to<T>;typename T::type;requires sizeof(T)>1;};
template<Addable T>requires std::integral<T>||std::floating_point<T> T sum(const std::vector<T>&values){T result{};for(const auto&[key,value]:values)result+=value;return result;}
void lambdas(){
auto f=[&,this,x=std::move(y)](int a,auto&&...rest)mutable noexcept->int{return a+sizeof...(rest);};
std::sort(items.begin(),items.end(),[](const Item&left,const Item&right){return left.priority<right.priority;});
connect(sender,[=]{first();second();},[](){});
if(auto it=map.find(key);it!=map.end()){use(it->second);}
if constexpr(std::is_same_v<T,int>)return;
auto text=R"(raw
   string)";
auto delimited=R"json({"a":1,
"b":[1,2]})json";
std::cout<<"value: "<<value<<" other: "<<other<<" and a longer piece of text here "<<another_value<<std::endl;
auto big=1'000'000ull+0xFFul+0b1010+1.5e+10f;
co_await task;co_yield value;
builder.setName("name").setValue(42).setCallback([](int result){log(result);}).setTimeout(1000).build();
int*p=new int[10];delete[]p;int&r=*p;int**pp=&p;a*b;a&&b;f(*p,&r,-1,!a,~b);
auto v=condition_one?value_one:condition_two?value_two_with_a_long_name:condition_three?value_three:default_value_here;
try{risky();}catch(const std::exception&e){log(e.what());}catch(...){throw;}
std::vector<int>numbers{1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32};
Matrix m={{1,2,3},{4,5,6},{7,8,9}};
return static_cast<int>(reinterpret_cast<uintptr_t>(p));
}
template<>struct hash<Key>{size_t operator()(const Key&k)const{return k.id;}};
template<typename...Ts>using Tuple=std::tuple<Ts...>;
export module demo;
static_assert(sizeof(int)==4,"int has to be four bytes wide on every platform that this code supports today");
