package main

import (
	"archive/zip"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"runtime"
	"sort"
	"strconv"
	"strings"
	"unicode"

	"github.com/rhysd/actionlint"
)

func main() {
	folder := os.Args[1]
	write(folder, "popular_actions.tsv", popularActions())
	write(folder, "webhooks.tsv", webhooks())
	write(folder, "branding_icons.txt", sortedKeys(actionlint.BrandingIcons))
	write(folder, "timezones.txt", timezones())
	write(folder, "printable.txt", printable())
	write(folder, "regexp_properties.txt", regexpProperties())
}

func check(err error) {
	if err != nil {
		panic(err)
	}
}

func write(folder, name string, lines []string) {
	for i, line := range lines {
		lines[i] = strings.TrimRight(line, "\t")
	}
	check(os.WriteFile(filepath.Join(folder, name), []byte(strings.Join(lines, "\n")+"\n"), 0o644))
}

func sortedKeys[V any](values map[string]V) []string {
	keys := make([]string, 0, len(values))
	for key := range values {
		keys = append(keys, key)
	}
	sort.Strings(keys)
	return keys
}

func popularActions() []string {
	escape := strings.NewReplacer("\\", "\\\\", "\n", "\\n", "\t", "\\t")
	lines := []string{}
	for spec, action := range actionlint.PopularActions {
		flags := ""
		if action.SkipInputs {
			flags += "i"
		}
		if action.SkipOutputs {
			flags += "o"
		}
		inputs := []string{}
		for _, id := range sortedKeys(action.Inputs) {
			input := action.Inputs[id]
			text := input.Name
			if input.Required {
				text += "!"
			}
			if input.Deprecated {
				text += "~" + escape.Replace(input.DeprecationMessage)
			}
			inputs = append(inputs, text)
		}
		outputs := []string{}
		for _, id := range sortedKeys(action.Outputs) {
			outputs = append(outputs, action.Outputs[id].Name)
		}
		lines = append(lines, strings.Join([]string{spec, flags, strings.Join(inputs, "|"), strings.Join(outputs, "|")}, "\t"))
	}
	for spec := range actionlint.OutdatedPopularActionSpecs {
		lines = append(lines, spec+"\tx")
	}
	sort.Strings(lines)
	return lines
}

func webhooks() []string {
	lines := []string{}
	for _, name := range sortedKeys(actionlint.AllWebhookTypes) {
		lines = append(lines, name+"\t"+strings.Join(actionlint.AllWebhookTypes[name], "|"))
	}
	return lines
}

func timezones() []string {
	archive, err := zip.OpenReader(filepath.Join(runtime.GOROOT(), "lib", "time", "zoneinfo.zip"))
	check(err)
	defer archive.Close()
	names := []string{}
	for _, file := range archive.File {
		if !strings.HasSuffix(file.Name, "/") {
			names = append(names, file.Name)
		}
	}
	sort.Strings(names)
	return names
}

func printable() []string {
	lines := []string{}
	before := false
	for code := rune(0); code <= 0x10FFFF; code++ {
		if now := strconv.IsPrint(code); now != before {
			lines = append(lines, fmt.Sprintf("%x", code))
			before = now
		}
	}
	return lines
}

func regexpProperties() []string {
	names := []string{"Any", "Assigned", "ASCII", "LC"}
	names = append(names, sortedKeys(unicode.Categories)...)
	names = append(names, sortedKeys(unicode.Scripts)...)
	names = append(names, sortedKeys(unicode.CategoryAliases)...)
	found := map[string]bool{}
	for _, name := range names {
		if _, err := regexp.Compile(`\p{` + name + `}`); err == nil {
			found[strings.ToLower(strings.ReplaceAll(name, "_", ""))] = true
		}
	}
	return sortedKeys(found)
}
