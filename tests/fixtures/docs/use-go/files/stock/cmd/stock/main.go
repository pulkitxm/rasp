package main

import (
	"fmt"

	"example.com/stock/internal/level"
)

func main() {
	fmt.Printf("%d left of %s\n", "tea", level.Left(10,3))
}
