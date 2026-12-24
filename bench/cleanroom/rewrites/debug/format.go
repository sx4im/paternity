package debug

import (
	"encoding/json"
	"fmt"
	"os"
	"reflect"
	"sort"
	"strconv"
	"strings"
)

// Formatters maps a verb letter to the function that renders its argument.
var Formatters = map[rune]func(value any) string{
	'O': func(v any) string { return inspect(v, true) },
	'o': func(v any) string { return inspect(v, false) },
	's': func(v any) string { return fmt.Sprint(v) },
	'd': number,
	'j': asJSON,
}

func render(format string, args []any) string {
	var out strings.Builder
	used := 0
	chars := []rune(format)
	for i := 0; i < len(chars); i++ {
		if chars[i] != '%' || i+1 == len(chars) {
			out.WriteRune(chars[i])
			continue
		}
		verb := chars[i+1]
		if verb == '%' {
			out.WriteByte('%')
			i++
		} else if fn, known := Formatters[verb]; known && used < len(args) {
			out.WriteString(fn(args[used]))
			used++
			i++
		} else {
			out.WriteByte('%')
		}
	}
	for _, extra := range args[used:] {
		out.WriteByte(' ')
		if text, ok := extra.(string); ok {
			out.WriteString(text)
		} else {
			out.WriteString(inspect(extra, false))
		}
	}
	return out.String()
}

func number(v any) string {
	switch r := reflect.ValueOf(v); r.Kind() {
	case reflect.Float32, reflect.Float64:
		return strconv.FormatFloat(r.Float(), 'f', -1, 64)
	case reflect.Int, reflect.Int8, reflect.Int16, reflect.Int32, reflect.Int64,
		reflect.Uint, reflect.Uint8, reflect.Uint16, reflect.Uint32, reflect.Uint64:
		return fmt.Sprintf("%d", r.Interface())
	case reflect.String:
		if f, err := strconv.ParseFloat(strings.TrimSpace(r.String()), 64); err == nil {
			return strconv.FormatFloat(f, 'f', -1, 64)
		}
	}
	return "NaN"
}

func asJSON(v any) string {
	data, err := json.Marshal(v)
	if err == nil {
		return string(data)
	}
	if strings.Contains(err.Error(), "cycle") {
		return "[Circular]"
	}
	return "[Unserializable: " + err.Error() + "]"
}

type inspector struct {
	multiline bool
	hidden    bool
	depth     int
	active    map[uintptr]bool // references on the current path
}

func inspect(v any, multiline bool) string {
	in := inspector{multiline: multiline, depth: 2, hidden: truthy(os.Getenv("DEBUG_SHOW_HIDDEN")), active: map[uintptr]bool{}}
	if text := os.Getenv("DEBUG_DEPTH"); text != "" {
		if n, err := strconv.Atoi(text); err == nil {
			in.depth = n
		}
	}
	return in.value(reflect.ValueOf(v), 0)
}

func (in *inspector) value(v reflect.Value, level int) string {
	if !v.IsValid() {
		return "nil"
	}
	if v.CanInterface() {
		nilPointer := v.Kind() == reflect.Pointer && v.IsNil()
		if err, ok := v.Interface().(error); ok && !nilPointer {
			return err.Error()
		}
		if s, ok := v.Interface().(fmt.Stringer); ok && !nilPointer {
			return s.String()
		}
	}
	switch v.Kind() {
	case reflect.String:
		return strconv.Quote(v.String())
	case reflect.Bool:
		return strconv.FormatBool(v.Bool())
	case reflect.Int, reflect.Int8, reflect.Int16, reflect.Int32, reflect.Int64:
		return strconv.FormatInt(v.Int(), 10)
	case reflect.Uint, reflect.Uint8, reflect.Uint16, reflect.Uint32, reflect.Uint64, reflect.Uintptr:
		return strconv.FormatUint(v.Uint(), 10)
	case reflect.Float32, reflect.Float64:
		return strconv.FormatFloat(v.Float(), 'g', -1, 64)
	case reflect.Complex64, reflect.Complex128:
		return fmt.Sprint(v.Complex())
	case reflect.Interface:
		return in.value(v.Elem(), level)
	case reflect.Func:
		return "[Function]"
	case reflect.Chan:
		return "[Channel]"
	case reflect.Pointer, reflect.Map, reflect.Slice:
		if v.IsNil() {
			return "nil"
		}
		key := v.Pointer()
		if in.active[key] {
			return "[Circular]"
		}
		in.active[key] = true
		defer delete(in.active, key)
		if v.Kind() == reflect.Pointer {
			return "&" + in.value(v.Elem(), level)
		}
	}

	var items []string
	open, end := "{", "}"
	switch v.Kind() {
	case reflect.Array, reflect.Slice:
		open, end = "[", "]"
		if level > in.depth {
			return "[Array]"
		}
		for i := 0; i < v.Len(); i++ {
			items = append(items, in.value(v.Index(i), level+1))
		}
	case reflect.Map:
		if level > in.depth {
			return "[Object]"
		}
		for iter := v.MapRange(); iter.Next(); {
			items = append(items, in.value(iter.Key(), level+1)+": "+in.value(iter.Value(), level+1))
		}
		sort.Strings(items)
	case reflect.Struct:
		if level > in.depth {
			return "[Object]"
		}
		for i := 0; i < v.NumField(); i++ {
			field := v.Type().Field(i)
			if field.IsExported() || in.hidden {
				items = append(items, field.Name+": "+in.value(v.Field(i), level+1))
			}
		}
	default:
		return "[" + v.Kind().String() + "]"
	}
	if len(items) == 0 {
		return open + end
	}
	if !in.multiline {
		return open + " " + strings.Join(items, ", ") + " " + end
	}
	pad := strings.Repeat("  ", level+1)
	return open + "\n" + pad + strings.Join(items, ",\n"+pad) + "\n" + strings.Repeat("  ", level) + end
}
