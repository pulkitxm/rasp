package level

import "testing"

func TestLeft(t *testing.T) {
	if got := Left(10, 3); got != 7 {
		t.Fatalf("got %d", got)
	}
}
