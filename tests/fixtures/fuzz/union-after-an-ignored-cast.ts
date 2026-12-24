let a = b as /* prettier-ignore */ any as /* k */ C | D;
let c = b as any as /* prettier-ignore */ C   |   D;
let d = b as /* prettier-ignore */ any as /* k */ C   | D; 
let e = (b as any) satisfies /* k */ C | D; // prettier-ignore
