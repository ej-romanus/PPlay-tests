package main

import "runtime/debug"

// A fault in Go ends the app without a word, because a window has nobody to write to. This way Windows notes it with other apps' faults.
func init() { debug.SetTraceback("wer") }
