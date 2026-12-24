// Package debug prints namespaced debugging messages selected by the DEBUG
// environment variable.
package debug

import (
	"fmt"
	"io"
	"os"
	"strconv"
	"strings"
	"sync"
	"time"
)

var (
	mu       sync.Mutex
	included []string
	excluded []string
	globalFn func(string)

	stderr    io.Writer = os.Stderr
	useColors           = detectColors()
	palette             = choosePalette()
)

func init() { Enable(os.Getenv("DEBUG")) }

// Debugger writes messages for one namespace.
type Debugger struct {
	// Log, when set, receives this namespace's lines instead of stderr.
	Log func(line string)

	namespace string
	color     int
	forced    *bool
	last      time.Time
}

// New returns a debugger for the namespace.
func New(namespace string) *Debugger {
	var hash uint32 = 2166136261
	for _, b := range []byte(namespace) {
		hash = (hash ^ uint32(b)) * 16777619
	}
	return &Debugger{namespace: namespace, color: palette[hash%uint32(len(palette))]}
}

// Extend returns a debugger named "parent:suffix".
func (d *Debugger) Extend(suffix string) *Debugger {
	child := New(d.namespace + ":" + suffix)
	child.Log = d.Log
	return child
}

// Namespace returns the debugger's name.
func (d *Debugger) Namespace() string { return d.namespace }

// Enabled reports whether messages are written.
func (d *Debugger) Enabled() bool {
	mu.Lock()
	defer mu.Unlock()
	if d.forced != nil {
		return *d.forced
	}
	return selected(d.namespace)
}

// SetEnabled forces this debugger on or off.
func (d *Debugger) SetEnabled(on bool) {
	mu.Lock()
	defer mu.Unlock()
	d.forced = &on
}

// Printf formats and writes a message if the debugger is enabled.
func (d *Debugger) Printf(format string, args ...any) {
	if !d.Enabled() {
		return
	}
	message := render(format, args)

	mu.Lock()
	now := time.Now()
	var elapsed time.Duration
	if !d.last.IsZero() {
		elapsed = now.Sub(d.last)
	}
	d.last = now
	sink := globalFn
	mu.Unlock()

	line := d.decorate(message, now, elapsed)
	if sink == nil {
		sink = d.Log
	}
	if sink != nil {
		sink(line)
		return
	}
	mu.Lock()
	defer mu.Unlock()
	fmt.Fprintln(stderr, line)
}

func (d *Debugger) decorate(message string, now time.Time, elapsed time.Duration) string {
	if useColors {
		code := "3" + strconv.Itoa(d.color)
		if d.color > 7 {
			code = "38;5;" + strconv.Itoa(d.color)
		}
		prefix := "  \x1b[" + code + ";1m" + d.namespace + " \x1b[0m"
		body := strings.ReplaceAll(message, "\n", "\n"+prefix)
		return prefix + body + " \x1b[" + code + "m+" + short(elapsed) + "\x1b[0m"
	}
	line := d.namespace + " " + message
	if !truthy(os.Getenv("DEBUG_HIDE_DATE")) {
		line = now.UTC().Format("2006-01-02T15:04:05.000Z") + " " + line
	}
	return line
}

func short(d time.Duration) string {
	switch {
	case d >= 24*time.Hour:
		return fmt.Sprintf("%.0fd", d.Hours()/24)
	case d >= time.Hour:
		return fmt.Sprintf("%.0fh", d.Hours())
	case d >= time.Minute:
		return fmt.Sprintf("%.0fm", d.Minutes())
	case d >= time.Second:
		return fmt.Sprintf("%.0fs", d.Seconds())
	}
	return fmt.Sprintf("%dms", d.Milliseconds())
}

// SetLog sends every namespace's lines to fn. A nil fn removes the override.
func SetLog(fn func(line string)) {
	mu.Lock()
	defer mu.Unlock()
	globalFn = fn
}

// Enable replaces the current selection with a space or comma separated list of
// patterns. "*" is a wildcard and a leading "-" excludes.
func Enable(namespaces string) {
	mu.Lock()
	defer mu.Unlock()
	included, excluded = nil, nil
	for _, item := range strings.FieldsFunc(namespaces, func(r rune) bool {
		return r == ',' || r == ' ' || r == '\t' || r == '\n'
	}) {
		if rest, found := strings.CutPrefix(item, "-"); found {
			excluded = append(excluded, rest)
		} else {
			included = append(included, item)
		}
	}
}

// Disable turns everything off and returns a string that Enable accepts to
// restore the previous selection.
func Disable() string {
	mu.Lock()
	items := append([]string(nil), included...)
	for _, pattern := range excluded {
		items = append(items, "-"+pattern)
	}
	mu.Unlock()
	Enable("")
	return strings.Join(items, ",")
}

// Enabled reports whether the namespace is selected.
func Enabled(namespace string) bool {
	mu.Lock()
	defer mu.Unlock()
	return selected(namespace)
}

func selected(namespace string) bool {
	if strings.HasSuffix(namespace, "*") {
		return true
	}
	for _, pattern := range excluded {
		if wildcard(pattern, namespace) {
			return false
		}
	}
	for _, pattern := range included {
		if wildcard(pattern, namespace) {
			return true
		}
	}
	return false
}

// wildcard matches text against a pattern in which "*" stands for any run.
func wildcard(pattern, text string) bool {
	parts := strings.Split(pattern, "*")
	if len(parts) == 1 {
		return pattern == text
	}
	rest, found := strings.CutPrefix(text, parts[0])
	if !found {
		return false
	}
	for _, part := range parts[1 : len(parts)-1] {
		at := strings.Index(rest, part)
		if at < 0 {
			return false
		}
		rest = rest[at+len(part):]
	}
	return strings.HasSuffix(rest, parts[len(parts)-1])
}

func truthy(value string) bool {
	switch strings.ToLower(value) {
	case "1", "true", "yes", "on", "enabled":
		return true
	}
	return false
}

func detectColors() bool {
	if value, set := os.LookupEnv("DEBUG_COLORS"); set {
		return truthy(value)
	}
	info, err := os.Stderr.Stat()
	return err == nil && info.Mode()&os.ModeCharDevice != 0
}

func choosePalette() []int {
	if os.Getenv("COLORTERM") != "" || strings.Contains(os.Getenv("TERM"), "256color") {
		return []int{20, 27, 33, 39, 44, 63, 69, 75, 99, 112, 129, 135, 166, 172, 178, 196, 202, 208, 214}
	}
	return []int{1, 2, 3, 4, 5, 6}
}
