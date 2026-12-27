// Package store keeps values.
package store

import (
	"errors"
	"fmt"

	alias "strings"
)

//go:generate echo done

const (
	first = iota // the first
	second
	third = 1 << 3
)

var ErrMissing = errors.New("missing")

type Number interface {
	~int | ~float64
}

type Store[K comparable, V any] struct {
	Values map[K]V `json:"values"` // by key
	count, size int
	next *Store[K, V]
	fn func(a int, b ...string) (n int, err error)
}

func Sum[T Number](values ...T) (total T) {
	for _, value := range values {
		total += value
	}
	return
}

func (s *Store[K, V]) Get(key K) (V, error) {
	if value, ok := s.Values[key]; ok {
		return value, nil
	} else if s.next != nil {
		return s.next.Get(key)
	}
	var none V
	return none, fmt.Errorf("%v: %w", key, ErrMissing)
}

func run(in <-chan int, out chan<- string) {
loop:
	for i := 0; i < 10; i++ {
		select {
		case v, ok := <-in:
			if !ok {
				break loop
			}
			out <- alias.Repeat("a", v*2+1)
		default:
			go func() { defer close(out) }()
		}
	}
	switch x := any(first).(type) {
	case int, string:
		fmt.Println(x, []int{1, 2, 3}[1:2], -first^second&^third)
		fallthrough
	default:
		/* nothing */
	}
	_ = map[string][]struct{ a, b int }{
		"one": {{1, 2}, {3, 4}},
		"three": nil,
	}
	text := `raw
  text`
	_ = text + "a" + 'b' + "\u00e9"
}
