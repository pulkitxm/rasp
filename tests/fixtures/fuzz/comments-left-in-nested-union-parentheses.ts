type A = keyof (Q | (R | S/* i */ 
// k
)/* j */ );
type B = (Q | (R | S/* i */ 
// k
)/* j */ )[];
type C = (Q | (R | S/* i */ 
// k
))[];
type D = (Q | (R | S/* i */ 
// k
)/* j */ )["a"];
type E = D & (Q | (R | S/* i */ 
// k
)/* j */ );
type F = Q | (R | S/* i */ 
// k
)/* j */;
