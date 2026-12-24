// Package jsmn splits JSON text into tokens that mark value boundaries.
package jsmn

import (
	"errors"
	"regexp"
	"strings"
)

// Type is the kind of a token.
type Type int

// Token types.
const (
	Undefined Type = 0
	Object    Type = 1 << 0
	Array     Type = 1 << 1
	String    Type = 1 << 2
	Primitive Type = 1 << 3
)

// Token describes one JSON value by its position in the input.
type Token struct {
	Type  Type
	Start int
	End   int
	Size  int
}

// Errors returned by Parse.
var (
	ErrNoMem = errors.New("jsmn: token slice is too small")
	ErrInval = errors.New("jsmn: malformed JSON")
	ErrPart  = errors.New("jsmn: JSON ends early")
)

type expect uint8

const (
	firstItem  expect = iota // an item or the closing bracket
	nextItem                 // an item, required after a comma
	colon                    // the colon after a key
	fieldValue               // the value after a colon
	separator                // a comma or the closing bracket
)

type level struct {
	kind  Type
	token int
	want  expect
}

// Parser keeps the progress made through one input.
type Parser struct {
	offset int
	count  int
	open   []level
}

// NewParser returns a parser ready for use.
func NewParser() *Parser { return &Parser{} }

// Init resets the parser for a new input.
func (p *Parser) Init() {
	p.offset, p.count, p.open = 0, 0, p.open[:0]
}

// Parse tokenizes js into tokens and returns the number of tokens used so far.
// With a nil slice nothing is stored and the result is the number required.
func (p *Parser) Parse(js []byte, tokens []Token) (int, error) {
	for p.offset < len(js) {
		var err error
		switch c := js[p.offset]; c {
		case ' ', '\t', '\r', '\n':
			p.offset++
		case '{':
			err = p.enter(Object, tokens)
		case '[':
			err = p.enter(Array, tokens)
		case '}':
			err = p.leave(Object, tokens)
		case ']':
			err = p.leave(Array, tokens)
		case ':':
			err = p.punctuate(colon, fieldValue)
		case ',':
			err = p.punctuate(separator, nextItem)
		case '"':
			err = p.str(js, tokens)
		default:
			err = p.primitive(js, tokens)
		}
		if err != nil {
			return p.count, err
		}
	}
	if len(p.open) > 0 {
		return p.count, ErrPart
	}
	return p.count, nil
}

func (p *Parser) top() *level {
	if len(p.open) == 0 {
		return nil
	}
	return &p.open[len(p.open)-1]
}

func (p *Parser) punctuate(need, then expect) error {
	l := p.top()
	if l == nil || l.want != need {
		return ErrInval
	}
	l.want = then
	p.offset++
	return nil
}

// allowed reports whether a value of the given type may appear here.
func (p *Parser) allowed(kind Type) bool {
	l := p.top()
	if l == nil {
		return true
	}
	switch l.want {
	case firstItem, nextItem:
		return l.kind == Array || kind == String
	case fieldValue:
		return true
	}
	return false
}

// add records a token and updates the enclosing container.
func (p *Parser) add(t Token, tokens []Token) error {
	if tokens != nil {
		if p.count >= len(tokens) {
			return ErrNoMem
		}
		tokens[p.count] = t
	}
	p.count++
	l := p.top()
	if l == nil {
		return nil
	}
	isKey := l.kind == Object && l.want != fieldValue
	// An object counts its keys, an array its elements.
	if (l.kind == Array || isKey) && tokens != nil {
		tokens[l.token].Size++
	}
	if isKey {
		l.want = colon
	} else {
		l.want = separator
	}
	return nil
}

func (p *Parser) enter(kind Type, tokens []Token) error {
	if !p.allowed(kind) {
		return ErrInval
	}
	index := p.count
	if err := p.add(Token{Type: kind, Start: p.offset, End: -1}, tokens); err != nil {
		return err
	}
	p.open = append(p.open, level{kind: kind, token: index, want: firstItem})
	p.offset++
	return nil
}

func (p *Parser) leave(kind Type, tokens []Token) error {
	l := p.top()
	if l == nil || l.kind != kind || (l.want != firstItem && l.want != separator) {
		return ErrInval
	}
	p.offset++
	if tokens != nil {
		tokens[l.token].End = p.offset
	}
	p.open = p.open[:len(p.open)-1]
	return nil
}

func isHex(c byte) bool {
	return c >= '0' && c <= '9' || c >= 'a' && c <= 'f' || c >= 'A' && c <= 'F'
}

func (p *Parser) str(js []byte, tokens []Token) error {
	if !p.allowed(String) {
		return ErrInval
	}
	for i := p.offset + 1; i < len(js); i++ {
		switch c := js[i]; {
		case c == '"':
			if err := p.add(Token{Type: String, Start: p.offset + 1, End: i}, tokens); err != nil {
				return err
			}
			p.offset = i + 1
			return nil
		case c < 0x20:
			return ErrInval
		case c == '\\':
			i++
			if i >= len(js) {
				return ErrPart
			}
			switch js[i] {
			case '"', '\\', '/', 'b', 'f', 'n', 'r', 't':
			case 'u':
				for n := 0; n < 4; n++ {
					i++
					if i >= len(js) {
						return ErrPart
					}
					if !isHex(js[i]) {
						return ErrInval
					}
				}
			default:
				return ErrInval
			}
		}
	}
	return ErrPart
}

func (p *Parser) primitive(js []byte, tokens []Token) error {
	if !p.allowed(Primitive) {
		return ErrInval
	}
	end := p.offset
scan:
	for ; end < len(js); end++ {
		switch js[end] {
		case ' ', '\t', '\r', '\n', ',', ':', ']', '}', '[', '{', '"':
			break scan
		}
	}
	atEnd := end == len(js)
	if atEnd && len(p.open) > 0 {
		return ErrPart
	}
	text := string(js[p.offset:end])
	if !validPrimitive(text) {
		if atEnd && truncated(text) {
			return ErrPart
		}
		return ErrInval
	}
	if err := p.add(Token{Type: Primitive, Start: p.offset, End: end}, tokens); err != nil {
		return err
	}
	p.offset = end
	return nil
}

var number = regexp.MustCompile(`^-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?$`)

func validPrimitive(s string) bool {
	return s == "true" || s == "false" || s == "null" || number.MatchString(s)
}

// truncated reports whether more input could turn s into a primitive.
func truncated(s string) bool {
	for _, word := range []string{"true", "false", "null"} {
		if strings.HasPrefix(word, s) {
			return true
		}
	}
	return s == "-" || number.MatchString(s+"0")
}
