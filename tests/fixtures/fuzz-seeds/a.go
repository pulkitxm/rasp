// Package a does things.
//
//	code
package a

import ("fmt"; m "math" // why
	_ "embed"

	. "strings")
//go:generate echo hi
const ( A = iota; B; C = 1<<A | 0X1F // tail
 )
type ( T[K comparable, V ~int|~string] struct { a, b int `json:"a"` // one
 long string; *Embedded; f func(int, ...string) (x, y int) }
 I interface { M(); fmt.Stringer; ~int } )
var x, y = map[string][]int{"a": {1,2}, "bb": nil}, [...]int{1:2, 3}
/* block */
func (t *T[K, V]) Do(ctx context.Context, xs ...int) (n int, err error) {
	defer func() { recover() }(); go f(xs...)
	for i := 0; i < 10; i++ { if i == 3 { continue } else if x := f(); x { break } else { goto end } }
	for range 3 {}; for k, v := range m { _ = k; _ = v }
	switch v := x.(type) { case int, string: fallthrough; case nil: default: }
	select { case ch <- 1: case v, ok := <-ch: _ = ok; default: }
end:
	s := a[1:2:3] ; p := &T[int,string]{a: 1}; r := 'x' ; raw := `a
  b`
	return n + -1*(2 &^ 3), nil // end
}
