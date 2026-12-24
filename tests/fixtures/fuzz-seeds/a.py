#!/usr/bin/env python3
"""Doc."""
from __future__ import annotations
import os,sys
@decorator( 1 )
class A(B,metaclass=C):
    '''Doc'''
    x:int=1 ; y=lambda a,*b,c=1,**d:a
    async def f(self,a:"int"=1,/,b=2,*,c)->None: # one
        async with a as b,c: await x
        return {k:v for k,v in z if k} if a else [*a,*b]
def g():
    try: pass
    except* (A,B) as e: raise X from e
    else: yield (a:=1)
    finally: del a[1:2,::3]
    match p:
        case {"a":1,**r} if r: print(f"{a!r:>{w}} {b=}", 'it\'s', b'x', 0XFF, 1E5)
        case [A(x=1),*_]|None: ...
    x = aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa + bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb * ccccccccccccccccccccccc - 1 # two
