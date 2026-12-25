package main

import (
	"bufio"
	"crypto/sha256"
	"fmt"
	"go/parser"
	"go/scanner"
	"go/token"
	"os"
)

func digest(path string) string {
	source, err := os.ReadFile(path)
	if err != nil {
		return "invalid"
	}
	if _, err := parser.ParseFile(token.NewFileSet(), path, source, 0); err != nil {
		return "invalid"
	}
	hash := sha256.New()
	files := token.NewFileSet()
	var lexer scanner.Scanner
	lexer.Init(files.AddFile(path, files.Base(), len(source)), source, nil, 0)
	for {
		_, kind, literal := lexer.Scan()
		if kind == token.EOF {
			return fmt.Sprintf("%x", hash.Sum(nil))
		}
		if kind == token.SEMICOLON {
			literal = ""
		}
		fmt.Fprintf(hash, "%d:%d:%s;", kind, len(literal), literal)
	}
}

func main() {
	lines := bufio.NewScanner(os.Stdin)
	lines.Buffer(nil, 1<<20)
	for lines.Scan() {
		fmt.Println(digest(lines.Text()))
	}
}
