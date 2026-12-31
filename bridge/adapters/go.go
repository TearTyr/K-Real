// The part of a worker for a Go file that is the same for every file (see
// bridge/bridge.kv). It is in one package with a copy of the file, so its own names all
// start with kv. The compiler puts `main` behind it (bridge/calls.kv).
package main

import (
	kvio "bufio"
	kvbytes "bytes"
	kvjson "encoding/json"
	kvfmt "fmt"
	kvmath "math"
	kvos "os"
	kvpath "path/filepath"
	kvreflect "reflect"
	kvruntime "runtime"
	kvsort "sort"
	kvtext "strconv"
	kvstrings "strings"
)

type kvError struct{ why, at string }

func kvFail(format string, args ...any) { panic(kvError{kvfmt.Sprintf(format, args...), ""}) }

// Things that stay here; Kravo has only their number.
var kvHeld []kvreflect.Value

func kvTypeName(t kvreflect.Type) string {
	return kvstrings.TrimLeft(kvstrings.ReplaceAll(t.String(), "main.", ""), "*")
}

// --- from Kravo ---

func kvKind(v any) string {
	switch v.(type) {
	case nil:
		return "none"
	case bool:
		return "a bool"
	case string:
		return "a text"
	case []any:
		return "a list"
	case map[string]any:
		return "a map"
	}
	if kvstrings.ContainsAny(string(v.(kvjson.Number)), ".eE") {
		return "a float"
	}
	return "an int"
}

func kvWrong(name, wanted string, v any) { kvFail("%s must be %s, not %s", name, wanted, kvKind(v)) }

func kvWhole(v any, name string) int64 {
	n, ok := v.(kvjson.Number)
	if ok {
		if i, err := n.Int64(); err == nil {
			return i
		}
		if d, err := n.Float64(); err == nil && d == kvmath.Trunc(d) && kvmath.Abs(d) < 9e18 {
			return int64(d)
		}
	}
	kvWrong(name, "an int", v)
	return 0
}

// The value as Go has it when the function does not say a type.
func kvFree(v any) any {
	switch x := v.(type) {
	case kvjson.Number:
		if i, err := x.Int64(); err == nil {
			return int(i)
		}
		d, _ := x.Float64()
		return d
	case []any:
		for i := range x {
			x[i] = kvFree(x[i])
		}
	case map[string]any:
		if held, ok := kvIsHeld(x); ok {
			return held.Interface()
		}
		for k := range x {
			x[k] = kvFree(x[k])
		}
	}
	return v
}

func kvIsHeld(m map[string]any) (kvreflect.Value, bool) {
	n, ok := m["__held__"].(kvjson.Number)
	if !ok {
		return kvreflect.Value{}, false
	}
	i, _ := n.Int64()
	if i < 1 || int(i) > len(kvHeld) {
		return kvreflect.Value{}, false
	}
	return kvHeld[i-1], true
}

func kvTake(v any, t kvreflect.Type, name string) kvreflect.Value {
	if m, ok := v.(map[string]any); ok {
		if held, ok := kvIsHeld(m); ok {
			if held.Type().AssignableTo(t) {
				return held
			}
			if held.Kind() == kvreflect.Pointer && held.Type().Elem().AssignableTo(t) {
				return held.Elem()
			}
			kvFail("%s must be a %s, not a %s", name, kvTypeName(t), kvTypeName(held.Type()))
		}
	}
	out := kvreflect.New(t).Elem()
	switch t.Kind() {
	case kvreflect.Bool:
		b, ok := v.(bool)
		if !ok {
			kvWrong(name, "a bool", v)
		}
		out.SetBool(b)
	case kvreflect.Int, kvreflect.Int8, kvreflect.Int16, kvreflect.Int32, kvreflect.Int64:
		i := kvWhole(v, name)
		if out.OverflowInt(i) {
			kvFail("%s is %d, which does not fit into %s", name, i, t)
		}
		out.SetInt(i)
	case kvreflect.Uint, kvreflect.Uint8, kvreflect.Uint16, kvreflect.Uint32, kvreflect.Uint64, kvreflect.Uintptr:
		i := kvWhole(v, name)
		if i < 0 || out.OverflowUint(uint64(i)) {
			kvFail("%s is %d, which does not fit into %s", name, i, t)
		}
		out.SetUint(uint64(i))
	case kvreflect.Float32, kvreflect.Float64:
		n, ok := v.(kvjson.Number)
		if !ok {
			kvWrong(name, "a number", v)
		}
		d, _ := n.Float64()
		out.SetFloat(d)
	case kvreflect.String:
		s, ok := v.(string)
		if !ok {
			kvWrong(name, "a text", v)
		}
		out.SetString(s)
	case kvreflect.Slice:
		if v == nil {
			break
		}
		if s, ok := v.(string); ok && t.Elem().Kind() == kvreflect.Uint8 {
			out.SetBytes([]byte(s))
			break
		}
		l, ok := v.([]any)
		if !ok {
			kvWrong(name, "a list", v)
		}
		out.Set(kvreflect.MakeSlice(t, len(l), len(l)))
		for i, x := range l {
			out.Index(i).Set(kvTake(x, t.Elem(), name+"["+kvtext.Itoa(i)+"]"))
		}
	case kvreflect.Array:
		l, ok := v.([]any)
		if !ok {
			kvWrong(name, "a list", v)
		}
		if len(l) != t.Len() {
			kvFail("%s must have %d items, not %d", name, t.Len(), len(l))
		}
		for i, x := range l {
			out.Index(i).Set(kvTake(x, t.Elem(), name+"["+kvtext.Itoa(i)+"]"))
		}
	case kvreflect.Map:
		m, ok := v.(map[string]any)
		if !ok {
			kvWrong(name, "a map", v)
		}
		out.Set(kvreflect.MakeMap(t))
		for k, x := range m {
			var key any = k
			if t.Key().Kind() != kvreflect.String && t.Key().Kind() != kvreflect.Interface {
				key = kvjson.Number(k)
			}
			out.SetMapIndex(kvTake(key, t.Key(), "a key of "+name), kvTake(x, t.Elem(), name+"."+k))
		}
	case kvreflect.Pointer:
		if v != nil {
			out.Set(kvreflect.New(t.Elem()))
			out.Elem().Set(kvTake(v, t.Elem(), name))
		}
	case kvreflect.Struct:
		m, ok := v.(map[string]any)
		if !kvOpen(t) {
			kvWrong(name, "a "+kvTypeName(t)+" that this file gave before", v)
		} else if !ok {
			kvWrong(name, "a map", v)
		}
		for i := 0; i < t.NumField(); i++ {
			f := t.Field(i)
			key := kvFieldName(f)
			x, ok := m[key]
			for k := range m {
				if !ok && kvstrings.EqualFold(k, key) {
					x, ok = m[k], true
				}
			}
			if ok {
				out.Field(i).Set(kvTake(x, f.Type, name+"."+key))
			}
		}
	case kvreflect.Interface:
		if v == nil {
			break
		}
		x := kvreflect.ValueOf(kvFree(v))
		if !x.Type().AssignableTo(t) {
			kvWrong(name, "a "+kvTypeName(t), v)
		}
		out.Set(x)
	default:
		kvFail("%s is a %s, which Kravo has nothing for", name, t)
	}
	return out
}

func kvFieldName(f kvreflect.StructField) string {
	tag := kvstrings.Split(f.Tag.Get("json"), ",")[0]
	if tag != "" && tag != "-" {
		return tag
	}
	return f.Name
}

// --- to Kravo ---

func kvQuote(o *kvbytes.Buffer, t string) {
	o.WriteByte('"')
	for _, c := range t {
		switch {
		case c == '"' || c == '\\':
			o.WriteByte('\\')
			o.WriteRune(c)
		case c < 32:
			kvfmt.Fprintf(o, "\\u%04x", c)
		default:
			o.WriteRune(c)
		}
	}
	o.WriteByte('"')
}

func kvKeep(o *kvbytes.Buffer, v kvreflect.Value) {
	kvHeld = append(kvHeld, v)
	kvfmt.Fprintf(o, "{\"__held__\":%d,\"type\":", len(kvHeld))
	kvQuote(o, kvTypeName(v.Type()))
	o.WriteByte('}')
}

// Whether all parts of a struct can be seen from outside.
func kvOpen(t kvreflect.Type) bool {
	for i := 0; i < t.NumField(); i++ {
		if !t.Field(i).IsExported() {
			return false
		}
	}
	return t.NumField() > 0
}

func kvGive(o *kvbytes.Buffer, v kvreflect.Value) {
	if !v.IsValid() {
		o.WriteString("null")
		return
	}
	switch v.Kind() {
	case kvreflect.Bool:
		o.WriteString(kvtext.FormatBool(v.Bool()))
	case kvreflect.Int, kvreflect.Int8, kvreflect.Int16, kvreflect.Int32, kvreflect.Int64:
		o.WriteString(kvtext.FormatInt(v.Int(), 10))
	case kvreflect.Uint, kvreflect.Uint8, kvreflect.Uint16, kvreflect.Uint32, kvreflect.Uint64, kvreflect.Uintptr:
		if v.Uint() > kvmath.MaxInt64 {
			kvFail("%d is too large for Kravo", v.Uint())
		}
		o.WriteString(kvtext.FormatUint(v.Uint(), 10))
	case kvreflect.Float32, kvreflect.Float64:
		d := v.Float()
		if kvmath.IsNaN(d) || kvmath.IsInf(d, 0) {
			kvFail("%v cannot be sent to Kravo", d)
		}
		t := kvtext.FormatFloat(d, 'g', -1, v.Type().Bits())
		if v.Kind() == kvreflect.Float32 {
			t = kvtext.FormatFloat(d, 'g', -1, 64)
		}
		if !kvstrings.ContainsAny(t, ".e") {
			t += ".0"
		}
		o.WriteString(t)
	case kvreflect.String:
		kvQuote(o, v.String())
	case kvreflect.Slice, kvreflect.Array:
		o.WriteByte('[')
		for i := 0; i < v.Len(); i++ {
			if i > 0 {
				o.WriteByte(',')
			}
			kvGive(o, v.Index(i))
		}
		o.WriteByte(']')
	case kvreflect.Map:
		names := map[string]kvreflect.Value{}
		order := []string{}
		for _, k := range v.MapKeys() {
			name := kvfmt.Sprint(k.Interface())
			names[name] = k
			order = append(order, name)
		}
		// A map has no order of its own: sorted, so that every run gives the same.
		kvsort.Strings(order)
		for i, name := range order {
			o.WriteString(map[bool]string{true: "{", false: ","}[i == 0])
			kvQuote(o, name)
			o.WriteByte(':')
			kvGive(o, v.MapIndex(names[name]))
		}
		if len(order) == 0 {
			o.WriteByte('{')
		}
		o.WriteByte('}')
	case kvreflect.Struct:
		if !kvOpen(v.Type()) {
			kvKeep(o, v)
			return
		}
		for i := 0; i < v.NumField(); i++ {
			o.WriteString(map[bool]string{true: "{", false: ","}[i == 0])
			kvQuote(o, kvFieldName(v.Type().Field(i)))
			o.WriteByte(':')
			kvGive(o, v.Field(i))
		}
		o.WriteByte('}')
	case kvreflect.Pointer:
		if v.IsNil() {
			o.WriteString("null")
		} else if v.Elem().Kind() == kvreflect.Struct && !kvOpen(v.Type().Elem()) {
			kvKeep(o, v)
		} else {
			kvGive(o, v.Elem())
		}
	case kvreflect.Interface:
		if v.IsNil() {
			o.WriteString("null")
		} else if e, ok := v.Interface().(error); ok {
			kvQuote(o, e.Error())
		} else {
			kvGive(o, v.Elem())
		}
	default:
		if v.IsNil() {
			o.WriteString("null")
		} else {
			kvKeep(o, v)
		}
	}
}

// --- the worker ---

var kvFile string

// The line of the file that was running last.
func kvPlace() string {
	at := make([]uintptr, 64)
	frames := kvruntime.CallersFrames(at[:kvruntime.Callers(3, at)])
	for {
		f, more := frames.Next()
		if kvpath.Base(f.File) == kvFile {
			return kvFile + ":" + kvtext.Itoa(f.Line)
		}
		if !more {
			return kvFile
		}
	}
}

func kvAnswer(functions map[string]any, line []byte, o *kvbytes.Buffer) {
	defer func() {
		p := recover()
		if p == nil {
			return
		}
		why, ok := p.(kvError)
		if !ok {
			why = kvError{kvfmt.Sprint(p), kvPlace()}
		}
		if why.at == "" {
			why.at = kvFile
		}
		o.Reset()
		o.WriteString("{\"err\":")
		kvQuote(o, why.why)
		o.WriteString(",\"at\":")
		kvQuote(o, why.at)
		o.WriteString("}\n")
	}()
	var question []any
	read := kvjson.NewDecoder(kvbytes.NewReader(line))
	read.UseNumber()
	if err := read.Decode(&question); err != nil {
		kvFail("%s", err.Error())
	}
	name := question[0].(string)
	if functions[name] == nil {
		kvFail("there is no function '%s'", name)
	}
	f := kvreflect.ValueOf(functions[name])
	t := f.Type()
	given := question[1:]
	n := t.NumIn()
	if t.IsVariadic() {
		if len(given) < n-1 {
			kvFail("%s needs at least %d arguments, not %d", name, n-1, len(given))
		}
	} else if len(given) != n {
		kvFail("%s needs %d arguments, not %d", name, n, len(given))
	}
	args := make([]kvreflect.Value, len(given))
	for i, x := range given {
		var want kvreflect.Type
		if t.IsVariadic() && i >= n-1 {
			want = t.In(n - 1).Elem()
		} else {
			want = t.In(i)
		}
		args[i] = kvTake(x, want, "argument "+kvtext.Itoa(i+1))
	}
	results := f.Call(args)
	if k := len(results); k > 0 && results[k-1].Type().String() == "error" {
		if !results[k-1].IsNil() {
			kvFail("%s", results[k-1].Interface().(error).Error())
		}
		results = results[:k-1]
	}
	o.WriteByte('[')
	if len(results) == 1 {
		kvGive(o, results[0])
	} else if len(results) == 0 {
		o.WriteString("null")
	} else {
		for i, r := range results {
			o.WriteString(map[bool]string{true: "[", false: ","}[i == 0])
			kvGive(o, r)
		}
		o.WriteByte(']')
	}
	o.WriteString("]\n")
}

func kvServe(functions map[string]any) {
	asked := kvio.NewReaderSize(kvos.NewFile(3, "questions"), 1<<16)
	answers := kvos.NewFile(4, "answers")
	first, err := asked.ReadString('\n')
	if err != nil {
		return
	}
	kvFile = kvstrings.TrimSpace(first)
	var o kvbytes.Buffer
	for {
		line, err := asked.ReadBytes('\n')
		if err != nil {
			return
		}
		o.Reset()
		kvAnswer(functions, line, &o)
		if _, err := answers.Write(o.Bytes()); err != nil {
			return
		}
	}
}
