package main

import (
	"encoding/json"
	"fmt"
	"math/rand"
	"os"
	"regexp"
	"strconv"
	"strings"
)

var pieces = []string{
	"a", "b", "é", "“", "x", "0", "_", " ", ".", "^", "$", "|", "(", ")", "(?:", "(?i)", "(?s)", "(?P<n>", "(?<m>",
	"*", "+", "?", "*?", "+?", "{2}", "{1,}", "{0,2}", "{,3}", "{", "}", "{a}", "{L}", "${{", "}}",
	"[", "]", "[^", "[a-z]", "[^a]", "[]a]", "[^]a]", "[a-]", "[-a]", "[[]", "[[:alpha:]]", "[[:^alpha:]]", "[[:word:]]", "[a&&b]", "[a--b]", "[a~~b]", "[\\]a]", "[\\d_]", "[\\pL]", "[\\p{L}]", "[\\x{61}]", "[\\x61]", "[\\-a]", "[a#b]", "[ ]",
	"\\p{L}", "\\P{L}", "\\pL", "\\PL", "\\p{Greek}", "\\p{^L}", "\\P{^L}", "\\p{Lu}", "\\x{201C}", "\\x{61}", "\\x61", "\\x{e9}",
	"\\d", "\\D", "\\w", "\\W", "\\s", "\\S", "\\b", "\\B", "\\A", "\\z", "\\a", "\\f", "\\t", "\\n", "\\r", "\\v",
	"\\.", "\\\\", "\\$", "\\{", "\\}", "\\[", "\\]", "\\(", "\\)", "\\-", "\\/", "\\\"", "\\'", "\\ ", "\\<", "\\>", "\\_", "\\@", "\\#", "\\&", "\\~", "\\%", "\\:", "\\,", "\\=", "\\!", "\\`", "\\;",
	"\\141", "\\012", "\\07", "\\0", "\\1", "\\C", "\\Q.*", "\\E", "\\Qa", "\\p{L", "\\p{Emoji}", "\\p{lowercase letter}", "\\p{^Han}", "\\p{Any}", "\\P{ASCII}", "\\p{White_Space}", "\\x{D800}", "[\\x{D800}-\\x{E001}]", "[\\x{41}-\\x{DFFF}]", "\\p{Cs}", "{30}", "{0,40}", "{34,}", "{0}", "(?)", "(?U)", "(?i-s:", "(?x)", "(?<=", "(?!", "(?ii)", "(?i-)", "(?P<>", "{1001}", "{2,1}", "{01}", "[[:foo:]]", "[a-\\d]", "[a-\\pL]", "\\x{110000}", "\\xg", "\\x+", "\\y", "#", "&", "&&", "~", "-", "/", "\"", "\t",
}

var texts = []string{"", "a", "b", "ab", "aab", "é", "“x”", "x0", "_", " a b ", "${{ a }}", "{L}", "{,3}", "x{,3}", "a.b", "a\nb", "\t", "]", "[", "a-b", "a&b", "&&", "~", "<a>", "α", "A", "0", "\\", "#", "\a", "\v", "}", "{", ".*", "a/b", "'", "\"", "a_b0", "\x00", "s", "ſ"}

func main() {
	seed, _ := strconv.ParseInt(os.Args[1], 10, 64)
	count, _ := strconv.Atoi(os.Args[2])
	random := rand.New(rand.NewSource(seed))
	out := json.NewEncoder(os.Stdout)
	for _, piece := range pieces {
		write(out, piece)
		write(out, piece+"+")
		write(out, "a"+piece+"b")
	}
	for done := 0; done < count; {
		var pattern strings.Builder
		for n := 1 + random.Intn(5); n > 0; n-- {
			pattern.WriteString(pieces[random.Intn(len(pieces))])
		}
		if write(out, pattern.String()) {
			done++
		}
	}
	fmt.Fprintln(os.Stderr, "done")
}

func write(out *json.Encoder, pattern string) bool {
	compiled, err := regexp.Compile(pattern)
	if err != nil {
		out.Encode([]any{pattern, nil})
		return true
	}
	matches := map[string]bool{}
	for _, text := range texts {
		matches[text] = compiled.MatchString(text)
	}
	out.Encode([]any{pattern, matches})
	return true
}
