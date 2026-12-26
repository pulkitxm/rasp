package x;

import a.Map.EntryA;
import a.Map.EntryB;
import a.Map.EntryC;
import a.Map.EntryD;
import a.Map.EntryE;
import a.Map.EntryF;
import a.Map.EntryG;
import a.Map.EntryH;
import a.Map.EntryI;
import a.Map.EntryJ;
import a.Map.EntryK;
import a.Map.EntryL;
import a.Map.EntryM;
import a.Map.EntryN;
import a.Map.EntryO;
import a.Map.EntryP;
import a.Map.EntryQ;
import a.Map.EntryR;
import a.Map.EntryS;
import a.Map.EntryT;
import a.Map.EntryU;
import a.Map.EntryV;

class A {
  Map.EntryA<String> a;
  Map.EntryB b;
  a.Map.EntryC<String> c;
  List<Map.EntryD<String>> d;
  Map<String>.EntryE e;
  Map<String>.EntryF<String> f;
  Map.EntryG<String>.Inner g;
  Object h = new Map.EntryH<String>();
  Object i = (Map.EntryI<String>) a;
  Object j = Map.EntryJ.go();
  Object k = Map.EntryK::go;
  Object l = Map::EntryL;
  Object m = EntryM.go();
  Object n = EntryN::go;
  Map.@Deprecated EntryO o;
  Map.@Deprecated EntryP<String> p;
  Object q = Map.<String>EntryQ();
  Object r = EntryR.<String>go();
  boolean s = a instanceof Map.EntryS<String> t;
  Map.EntryT<String>[] u;
  Object v = Map.EntryU[0];
  EntryV[] w;
}
