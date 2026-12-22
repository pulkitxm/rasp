class CollectionTypeMismatchX { void q() { List<Integer> numbers = Arrays.asList(1, 2, 3);
numbers.remove("string"); // violation: String cannot be in Integer list

Map<String, Integer> map = new HashMap<>();
map.get(42); // violation: Integer key cannot be in String-keyed map

Set<String> names = new HashSet<>(); 
names.contains(123); // violation: Integer cannot be in String set } }
