; Derived from the injections of Freed-Wu/tree-sitter-tmux
; (https://github.com/Freed-Wu/tree-sitter-tmux), queries/injections.scm of the tree-sitter-tmux
; crate 0.1.5, under the MIT License.
;
; Changed for illumine: only the shell commands are injected, as Bash, since illumine has no
; grammar for the `comment` and `tmuxf` injections of the rest, and the condition of
; `if-shell -F`, a format rather than a command, is not.

([
  (detach_client_directive (shell) @injection.content)
  (display_popup_directive (shell) @injection.content)
  (pipe_pane_directive (shell) @injection.content)
  (run_shell_directive (shell) @injection.content)
]
  (#set! injection.language "bash"))

; The flags and the target pane between them are one group, so a `-F` before or after the
; pane keeps the format out of Bash.
((if_shell_directive
  [(command_line_option) @_flags (pane)]*
  .
  (shell) @injection.content)
  (#not-match? @_flags "^-[A-Za-z]*F")
  (#set! injection.language "bash"))
