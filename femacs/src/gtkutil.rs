// femacs: port of src/gtkutil.c @ fd7afced403.
//
// One-to-one port (PORTING.md): the same statements in the same order, the same names (function,
// macro, struct, struct field, file-scope object, local), the same control flow and the same error
// model.  The non-`static` C definitions carry `#[unsafe(no_mangle)]` (PORTING.md 0.2); the C
// `static` helpers stay plain `unsafe fn`.
//
// **This file is one of P-86's class: the frozen configuration compiles none of it.**  `gtkutil.o`
// joins `GTK_OBJ` only in the `USE_GTK` branch of the build (`configure.ac` 3827's
// `GTK_OBJ="gtkutil.o $GTK_OBJ"`, under the `emacs_cv_gtk_compiles = yes` arm whose 3825
// `AC_DEFINE ([USE_GTK], [1])` is what opens this file's own `#ifdef USE_GTK`, and
// `emacs/src/Makefile.in` 182/452 puts `$(GTK_OBJ)` in the object list), `USE_GTK` is `undef` in
// `docs/baseline/config/darwin-arm64.macros.tsv` 3861, and
// `docs/baseline/frozen-build-sources.txt` lists no `gtkutil.o` for this target - so the text can
// never be *compiled* here.  Note the difference from the class P-86 was written for: this file's
// own conditions are all *decided* (`python3 tools/check-cond-eval.py src/gtkutil.c` ->
// `212 conditions, 1 unknown, 1 disagreements [NOT VERIFIED]`, the unknown and the disagreement
// both at C 6652, far past this slice), so `extract-abi.py`'s checklist is **not** empty and the
// `--check` reading in the ledger's Evidence is not vacuous.  What the ledger adds is P-86 ②'s
// substitute shape - the **C line-range table**, accounting for every line of the reference -
// beside the `## Evidence` readings and the `## Deviations`.
//
// **This batch is P-86 ④'s first slice: C 1-1296.**  It ends at the `}` of `xg_frame_set_char_size`
// (C 1176-1296); **the next live definition is `xg_frame_set_size_and_position` (C 1316-1397)**,
// the first item of the next lane's slice (C 1313-1315 is its comment and `void` line, and
// C 1301-1311 is the `#if 0` block holding `xg_height_or_width_changed` - dead text C itself
// excludes).
//
//   * the **file gate** is `feature = "use_gtk"` (`USE_GTK`, `configure.ac` 3825's `AC_DEFINE`),
//     on every item *and on the include graph* (P-86 ⑧);
//   * the slice's own conditions are C 33's `#ifndef HAVE_PGTK` (feature `have_pgtk`), C 51's
//     `#ifdef HAVE_XINPUT2`, C 55's `#ifdef HAVE_XFT`, C 59-64's `#ifdef HAVE_GTK3` pair, C 66's
//     `#ifdef HAVE_XDBE`, C 104/1023/1065/1104's `GTK_CHECK_VERSION (...)` (below), C 108's
//     `#ifndef HAVE_GTK3`, C 110's `#ifdef HAVE_FREETYPE`, C 142's `#ifdef HAVE_XWIDGETS`, C 204's
//     `#ifndef HAVE_PGTK`, C 237/246/259's three `#ifndef HAVE_PGTK` declarators, C 270/287/290's
//     version/GTK3 pair, C 306/331/366/372's `#ifndef HAVE_PGTK` blocks in the display functions,
//     C 428's `#if defined USE_CAIRO && !defined HAVE_GTK3` and C 512/544/552's cairo/GTK3 pair -
//     all decided by the frozen table, and **both arms of every one of them are carried**;
//   * `GTK_CHECK_VERSION (major, minor, micro)` is decided by the reference's *own* text, not by a
//     `configure` macro: `xterm.h` 73-75 is `#ifndef USE_GTK / #define GTK_CHECK_VERSION(i, j, k)
//     false / #endif`, the definition the frozen configuration evaluates (a `use_gtk` build takes
//     GTK's own `gtk/gtkversion.h`).  The port's arms are the derived-condition features
//     `gtk_check_version_ge_3_10` and `gtk_check_version_ge_3_22` (the `android_api_ge_9` /
//     `android_api_le_11` naming, `docs/baseline/feature-coverage.tsv`), **neither registered in
//     this tree** (see `## Owed`);
//   * the include graph reaches **placeholders**: `include/gtkutil.rs` (the whole `xg_*` prototype
//     block and the three `xg_*_cb_data` records, which is why this unit declares the pieces it
//     uses at their C position - P-72 rule 4) and `include/pgtkterm.rs` (the pgtk records, which the
//     `have_pgtk` arms need).  `docs/ports/gtkutil.md` owes those moves.
//
// **The toolkit surface is declared in this unit (P-88 ①, and P-90 keeps that allowance for this
// round), and this batch is `text-only` (P-86 ③⑵).**  Measured on this machine:
// `ls -d /opt/homebrew/include/gtk-3.0 /opt/homebrew/include/gtk-4.0` -> both absent; `pkg-config`
// is not installed; no `gtk/gtk.h` or `gdk/gdk.h` under `/opt/homebrew`, `/usr/local` or `/Library`.
// So **GDK and GTK** records and entry points cite the header alone (no line, no probe) and every
// size, offset and enum width of theirs is UNVERIFIED - no arm flip is possible and no layout
// assertion is written for them.  **GLib/GObject, cairo and X11 *are* on this machine**
// (`/opt/homebrew/include/glib-2.0`, GLib 2.90.0, with the generated `glibconfig.h` under
// `/opt/homebrew/Cellar/glib/2.90.0/lib/glib-2.0/include`; `/opt/homebrew/include/cairo`, cairo
// 1.18.4; `/opt/homebrew/include/X11`), so their declarations quote the header and line they were
// read from and `GList`'s layout is a real clang reading (Evidence ②).  P-88 ⑤/P-90 ③: the move
// into a dedicated SDK mirror is owed (`## Owed`), and this unit's copy is the one to drop then.
//
// `docs/ports/gtkutil.md` carries the C line ranges, the acceptance readings, every deviation and
// the items the integrator owes.  No behaviour of this file was executed anywhere: there is no GTK
// tree to compile the arm against and no GTK target to run it on.

#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code,
         unused_imports, unused_macros, unused_variables, unused_unsafe, static_mut_refs,
         unsafe_op_in_unsafe_fn, unused_assignments, unused_parens, unused_mut,
         unreachable_code, unused_labels, while_true, unused_comparisons,
         overflowing_literals, unused_must_use, clippy::all)]

include!("include/config.rs");                 // C 20: `#include <config.h>`

/* C 22: `#ifdef USE_GTK` - the file gate.  C 23 through the end of the file sit inside it, and
   every `include!` below carries it (P-86 ⑧).  */

#[cfg (feature = "use_gtk")]
include!("../lib/include/float.in.rs");        // C 23: `#include <float.h>`
#[cfg (feature = "use_gtk")]
include!("../lib/include/stdio.rs");           // C 24: `#include <stdio.h>`
#[cfg (feature = "use_gtk")]
include!("../lib/include/stdlib.rs");          // C 25: `#include <stdlib.h>`
#[cfg (feature = "use_gtk")]
include!("../lib/include/c-ctype.rs");         // C 27: `#include <c-ctype.h>`

/* C 29-32: the four C headers this slice's records and calls come from.  Each `include!`
   carries the file gate (P-86 ⑧); `lisp.h` is first, C's own order (PORTING.md 0.1-14).  */
#[cfg (feature = "use_gtk")]
include!("include/lisp.rs");                   // C 29: `#include "lisp.h"`
/* C 29's `"lisp.h"` chain (lisp.h 30/33): `<string.h>` for `strlen`/`strcpy`/`memcpy`/`strstr`
   and `<limits.h>` for `INT_MAX` (C 277/696/700/719).  `include/lisp.rs` carries neither mirror
   (its own note records the intprops/sys-limits omission), so the two edges are here, at the C
   position that makes the names visible.  */
#[cfg (feature = "use_gtk")]
include!("../lib/include/string.rs");          // lisp.h 30: `#include <string.h>`
#[cfg (feature = "use_gtk")]
include!("../lib/include/limits.in.rs");       // lisp.h 33: `#include <limits.h>`

#[cfg (feature = "use_gtk")]
include!("include/dispextern.rs");             // C 30: `#include "dispextern.h"`
#[cfg (feature = "use_gtk")]
include!("include/frame.rs");                  // C 31: `#include "frame.h"`
#[cfg (feature = "use_gtk")]
include!("include/systime.rs");                // C 32: `#include "systime.h"`

/* C 33-41.  The two arms of C's `#ifndef HAVE_PGTK` are the two `include!`s and the two `xp_output`
   typedefs below; `xterm.h`'s mirror is `include/xterm.rs`, `xsettings.h`'s is
   `include/xsettings.rs`.  C 35/38's `#define xp x` / `#define xp pgtk` is a *token* macro C uses
   inside an expression (`f->output_data.xp`), which Rust cannot spell: every use site writes the
   union member C's own `#define` selects (one `## Deviations` entry).  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
include!("include/xterm.rs");                  // C 34: `#include "xterm.h"`
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
type xp_output = x_output;                     // C 36: `typedef struct x_output xp_output;`
#[cfg (all (feature = "use_gtk", feature = "have_pgtk"))]
include!("include/xsettings.rs");              // C 39: `#include "xsettings.h"`
#[cfg (all (feature = "use_gtk", feature = "have_pgtk"))]
type xp_output = pgtk_output;                  // C 40: `typedef struct pgtk_output xp_output;`
/* The same two headers give C's `Display` two faces - `xterm.h` reaches Xlib's record and pgtk's
   `pgtkterm.h` 50 is `typedef struct _GdkDisplay Display;`, which the port cannot alias
   (`src/pgtkgui.rs` 99-101 records why).  C 4430's `xg_get_widget_from_map` is the one place
   either face's `Display` is a parameter type, and `FRAME_X_DISPLAY!` yields `*mut Display` in one
   face and `*mut GdkDisplay` in the other, so the parameter is spelled through this alias (the
   `xp_output` shape above) and agrees with its callers in both.  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
type xp_display = Display;
#[cfg (all (feature = "use_gtk", feature = "have_pgtk"))]
type xp_display = GdkDisplay;
/* C 30/33 of `gtkutil.h` give C's `EVENT` two faces too: `#define EVENT GdkEvent` under `HAVE_PGTK`
   and `#define EVENT XEvent` otherwise, which is why C 5118's parameter is spelled either way in
   one text.  The port carries the alias (the `xp_output`/`xp_display` shape above), and the
   twenty-fourth slice's function is its only user.  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
type EVENT = XEvent;
#[cfg (all (feature = "use_gtk", feature = "have_pgtk"))]
type EVENT = GdkEvent;

#[cfg (all (feature = "use_gtk", feature = "have_gtk3"))]
include!("include/emacsgtkfixed.rs");          // C 63: `#include "emacsgtkfixed.h"`

/* C 42-47: the rest of the C headers.  `gtkutil.h`'s mirror is a placeholder (it carries the
   include guard alone), so the `xg_*` names this unit uses are declared where C's text uses them -
   `xg_list_node` at C 619-630 and `xg_wm_set_size_hint` at C 1209 (P-72 rule 4), both owed to that
   mirror; `window.h`, `termhooks.h`, `keyboard.h` and `coding.h`'s mirrors carry this slice's
   `SSDATA`/`ENCODE_FILE`/`ENCODE_UTF_8`.  */
#[cfg (feature = "use_gtk")]
include!("include/blockinput.rs");             // C 42: `#include "blockinput.h"`
#[cfg (feature = "use_gtk")]
include!("include/window.rs");                 // C 43: `#include "window.h"`
#[cfg (feature = "use_gtk")]
include!("include/gtkutil.rs");                // C 44: `#include "gtkutil.h"`
/* C 44's chain: `"gtkutil.h"` 27's `#include "../lwlib/lwlib-widget.h"`, which declares the
   `widget_value` record C 2289 onward takes.  The mirror is `femacs/lwlib/include/lwlib-widget.rs`
   (the `src/pgtkmenu.rs` 95 device).  */
#[cfg (feature = "use_gtk")]
include!("../lwlib/include/lwlib-widget.rs");
#[cfg (feature = "use_gtk")]
include!("include/termhooks.rs");              // C 45: `#include "termhooks.h"`
#[cfg (feature = "use_gtk")]
include!("include/keyboard.rs");               // C 46: `#include "keyboard.h"`
#[cfg (feature = "use_gtk")]
include!("include/coding.rs");                 // C 47: `#include "coding.h"`

/* C 49-68: the third-party headers.  `<gdk/gdkkeysyms.h>` (C 49) is GDK's, and GDK's and GTK's
   names are the section marked `C 44/49's chain` below; `<gtk/gtk.h>` itself arrives through
   `"gtkutil.h"` (C 44, whose C 26 includes it) - which is why the section stands here, at the first
   direct third-party include, and holds the whole surface.  */
// C 49: `#include <gdk/gdkkeysyms.h>` (GDK; absent from the tree and from this machine)
/* C 51-53: `#ifdef HAVE_XINPUT2` / `#include <X11/extensions/XInput2.h>` / `#endif`.  XInput2 is
   `undef` in the frozen table; the header is X11's own (an SDK surface whose mirror is
   `include/xlib.rs`, which this slice reaches through `include/xterm.rs`), and this slice takes no
   name from it - C 1033 uses the *feature* alone.  */
/* C 55-57: `#ifdef HAVE_XFT` / `#include <X11/Xft/Xft.h>` / `#endif`.  `HAVE_XFT` is `undef`, and
   this slice takes no name from Xft.  */
/* C 59-64: `#ifdef HAVE_GTK3` / `#ifndef HAVE_PGTK` / `#include <gtk/gtkx.h>` / `#endif` /
   `#include "emacsgtkfixed.h"` / `#endif`.  `gtkx.h` is GTK's (nothing in this slice comes from
   it); `emacsgtkfixed.h`'s mirror is `include/emacsgtkfixed.rs` and this slice takes
   `emacs_fixed_new`'s family from it in a later slice, not here.  */
/* C 66-68: `#ifdef HAVE_XDBE` / `#include <X11/extensions/Xdbe.h>` / `#endif`.  `HAVE_XDBE` is
   `undef`, and this slice takes no name from Xdbe.  */

/* ----------------------------------------------------------------------------------------------
   C 44/49's chain: `<gtk/gtk.h>` (through `"gtkutil.h"` 26; C 44) and `<gdk/gdkkeysyms.h>`
   (C 49), plus the GLib/GObject and cairo surfaces those pull in - and, under `HAVE_PGTK`,
   `"gtkutil.h"` 29's `"pgtkterm.h"`.  The third-party declarations now live in their single
   mirror, `femacs/src/include/gtk.rs` (P-90 ①/②/③; the P-88 ⑤ move-back took them out of this
   unit), and the pgtk records/accessors in `include/pgtkterm.rs`; the two edges below reach them
   at C's own include position.  The header mirrors that own those `#include`s carry the same
   edges (`include/pgtkterm.rs` C 31); `include/gtkutil.rs`'s C 26 edge is owed - see `## Owed`
   in `docs/ports/gtkutil.md`.  GLib, cairo and X11 *are* on this machine, so their declarations
   quote the header and line and `GList`/`GError`/`GType`'s layouts are real clang readings;
   **GDK and GTK are not**, so their citations name the header alone and every value of theirs is
   a placeholder (P-88 ②, `UNVERIFIED`).  */
#[cfg (feature = "use_gtk")]
include!("include/gtk.rs");                    // C 44's chain: `"gtkutil.h"` 26's `<gtk/gtk.h>`
#[cfg (all (feature = "use_gtk", feature = "have_pgtk"))]
include!("include/pgtkterm.rs");               // C 44's chain: `"gtkutil.h"` 29's `"pgtkterm.h"`
/* X11 names this slice calls that `include/xlib.rs` does not carry yet (it declares the ones its
   own arms needed), plus the five `XSizeHints` flag constants C 1062-1112 tests.  X11 *is* on this
   machine (`/opt/homebrew/include/X11`), so each quotes its line, and each is owed to that mirror
   (the `src/xfns.rs` 210-218 shape).  */
/// C: Xutil.h 102/103/105: `#define USPosition (1L << 0)` / `#define USSize (1L << 1)` /
/// `#define PPosition (1L << 2)`, and Xutil.h 74/75: `#define XNegative 0x0010` /
/// `#define YNegative 0x0020`.  `size_hint_flags` is C's `int` (frame.h 610), so every use site
/// writes C's usual-arithmetic conversion.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const USPosition: c_long = 1 << 0;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const PPosition: c_long = 1 << 2;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const XNegative: c_int = 0x0010;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const YNegative: c_int = 0x0020;
/// C: X.h 607: `#define XYPixmap 1 /* depth == drawable depth */` - C 398/403/416's `XGetImage`
/// format argument - and X.h 201: `#define ConfigureNotify 22`, C 1274's `x_wait_for_event`
/// argument.  `include/xlib.rs`'s `x11_constants` carries neither (`include/xterm.rs` 103's
/// `use` list is the mechanism the mirror uses for the eleven it needs), so both stand here and
/// `## Owed` records the move.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const XYPixmap: c_int = 1;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const ConfigureNotify: c_int = 22;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" {
  /// C 393-394/397-398/402-403: `XGetGeometry (FRAME_X_DISPLAY (f), pix, &wunused, &iunused,
  /// &iunused, &width, &height, &uunused, &depth);` / `XImage *xim = XGetImage (…);`
  /// C: Xlib.h 2630-2640: `extern Status XGetGeometry (Display *, Drawable, Window *, int *,
  /// int *, unsigned int *, unsigned int *, unsigned int *, unsigned int *);`
  pub fn XGetGeometry (display: *mut Display, d: Drawable, root_return: *mut Window,
                       x_return: *mut c_int, y_return: *mut c_int,
                       width_return: *mut c_uint, height_return: *mut c_uint,
                       border_width_return: *mut c_uint, depth_return: *mut c_uint) -> c_int;
}

/* X11 names the second slice (C 1297-2281) calls that `include/xlib.rs` does not carry yet, plus
   the `XSizeHints` flag and the ten `*Gravity` ids its common bodies test.  X11 *is* on this
   machine (`/opt/homebrew/include/X11`), so each quotes its line, and each is owed to that mirror
   (the `src/xfns.rs` 210-218 shape).  */
/// C: Xutil.h 103: `#define USSize (1L << 1)` - C 1342's `flags |= USSize;` and C 2082's
/// `if (flags & USSize)`.  `flags`/`size_hint_flags` are C's `int` (frame.h 610), so every use
/// site writes C's usual-arithmetic conversion (with `USPosition` at Xutil.h 102, below).
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const USSize: c_long = 1 << 1;
/// C: X.h 422-431: `#define NorthWestGravity 1` / `NorthGravity 2` / `NorthEastGravity 3` /
/// `WestGravity 4` / `CenterGravity 5` / `EastGravity 6` / `SouthWestGravity 7` /
/// `SouthGravity 8` / `SouthEastGravity 9` / `StaticGravity 10` - the ten `win_gravity`
/// comparisons C 2054-2072 makes.  (A pgtk build reads the same ten from `pgtkgui.h`; the mirror
/// is the placeholder, so the arm is owed - `## Owed`.)
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const NorthWestGravity: c_int = 1;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const NorthGravity: c_int = 2;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const NorthEastGravity: c_int = 3;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const WestGravity: c_int = 4;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const CenterGravity: c_int = 5;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const EastGravity: c_int = 6;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const SouthWestGravity: c_int = 7;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const SouthGravity: c_int = 8;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const SouthEastGravity: c_int = 9;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const StaticGravity: c_int = 10;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" {
  /// C 1432: `if (XQueryColor (FRAME_X_DISPLAY (f), FRAME_X_COLORMAP (f), &xbg))`
  /// C: Xlib.h 2967-2969: `extern int XQueryColor (Display *, Colormap, XColor *);` (C's
  /// `Emacs_Color` is `XColor` in this arm, dispextern.h 46-48, so the pointer is C's).
  pub fn XQueryColor (display: *mut Display, colormap: Colormap, def_in_out: *mut Emacs_Color)
		      -> c_int;
  /// C 1736: `XVisualIDFromVisual (FRAME_X_VISUAL (f))`
  /// C: Xlib.h 1724-1726: `extern VisualID XVisualIDFromVisual (Visual *);`
  pub fn XVisualIDFromVisual (visual: *mut Visual) -> VisualID;
  /* C 2176's `XSync (FRAME_X_DISPLAY (f1), False);` declaration moved to `include/xlib.rs` in the
     sixty-sixth `xterm` slice (P-90 5's move-back): gtkutil.rs reaches that mirror and C's `False`
     is its `0` (Xlib.h 81), which is what the mirror's `Bool` parameter takes.  */
}

/* ----------------------------------------------------------------------------------------------
   C 70-146: this file's own declarations, in C's order.
   ---------------------------------------------------------------------------------------------- */

/* C 70-78: `#ifdef HAVE_GTK3` / the three dialog text ids / `#else` / GTK2's three stock ids /
   `#endif`.  The GTK3 arm's values are C's own string literals; the GTK2 arm's are
   gtk/gtkstock.h's macros, and no header on this machine defines them, so the arm is carried as
   C writes it - the three names are named by the GTK2 arm's bodies and are owed (`## Owed`).  */
/// C 71-73: `#define XG_TEXT_CANCEL "Cancel"` / `#define XG_TEXT_OK "OK"` /
/// `#define XG_TEXT_OPEN "Open"`
#[cfg (all (feature = "use_gtk", feature = "have_gtk3"))]
macro_rules! XG_TEXT_CANCEL { () => { c"Cancel" }; }
#[cfg (all (feature = "use_gtk", feature = "have_gtk3"))]
macro_rules! XG_TEXT_OK { () => { c"OK" }; }
#[cfg (all (feature = "use_gtk", feature = "have_gtk3"))]
macro_rules! XG_TEXT_OPEN { () => { c"Open" }; }
/// C 75-77: `#define XG_TEXT_CANCEL GTK_STOCK_CANCEL` / `#define XG_TEXT_OK GTK_STOCK_OK` /
/// `#define XG_TEXT_OPEN GTK_STOCK_OPEN`
#[cfg (all (feature = "use_gtk", not (feature = "have_gtk3")))]
macro_rules! XG_TEXT_CANCEL { () => { GTK_STOCK_CANCEL }; }
#[cfg (all (feature = "use_gtk", not (feature = "have_gtk3")))]
macro_rules! XG_TEXT_OK { () => { GTK_STOCK_OK }; }
#[cfg (all (feature = "use_gtk", not (feature = "have_gtk3")))]
macro_rules! XG_TEXT_OPEN { () => { GTK_STOCK_OPEN }; }

/* C 81-82: C's two `static` forward declarations inside the `#ifdef HAVE_GTK3` arm:

     static void emacs_menu_bar_get_preferred_width (GtkWidget *, gint *, gint *);
     static GType emacs_menu_bar_get_type (void);

   PORTING.md 0.1-12 drops forward declarations (Rust has none and its items are order-independent);
   `emacs_menu_bar_get_preferred_width`'s definition stays at C 166-177 below, and
   `emacs_menu_bar_get_type`'s belongs to C 94's `G_DEFINE_TYPE` (owed, below).  */

/// C 84-87: `typedef struct _EmacsMenuBar { GtkMenuBar parent; } EmacsMenuBar;`
#[cfg (all (feature = "use_gtk", feature = "have_gtk3"))]
#[repr(C)]
pub struct EmacsMenuBar
{
  pub parent: GtkMenuBar,        // C: `GtkMenuBar parent;`
}
/// C 89-92: `typedef struct _EmacsMenuBarClass { GtkMenuBarClass parent; } EmacsMenuBarClass;`
#[cfg (all (feature = "use_gtk", feature = "have_gtk3"))]
#[repr(C)]
pub struct EmacsMenuBarClass
{
  pub parent: GtkMenuBarClass,   // C: `GtkMenuBarClass parent;`
}

/* C 94: `G_DEFINE_TYPE (EmacsMenuBar, emacs_menu_bar, GTK_TYPE_MENU_BAR)`.  GLib's own definition
   is `gtype.h` 1840 (`#define G_DEFINE_TYPE(TN, t_n, T_P) G_DEFINE_TYPE_EXTENDED (TN, t_n, T_P, 0,
   {})`), whose `gtype.h` 1826-1839 documentation says the macro "declares a class initialization
   function, an instance initialization function ... and a static variable named `t_n_parent_class`
   pointing to the parent class.  Furthermore, it defines a `*_get_type()` function."  The
   expansion (`_G_DEFINE_TYPE_EXTENDED_BEGIN`/`_END`, gtype.h 2293/2317/2339/2348) is the type
   registration boilerplate and needs `GTK_TYPE_MENU_BAR`, `sizeof (EmacsMenuBar)`,
   `sizeof (EmacsMenuBarClass)`, `GTypeInfo` and `g_type_register_static_simple` - three of them
   GTK's, and GTK is not on this machine.  **PORTING.md has no entry for an item-defining macro of
   a third-party header** (its §11 owes one), so this unit carries C's invocation here and leaves
   the two names the expansion introduces that this slice reads and calls -
   `emacs_menu_bar_parent_class` (C 172) and `emacs_menu_bar_get_type` (C 182) - to it,
   `docs/ports/gtkutil.md` recording the expansion as owed.  */

/* C 97-102: the `#ifndef HAVE_PGTK` arm's four forward declarations (they are definitions at
   C 6360-6448, outside this slice), dropped per PORTING.md 0.1-12; their parameter types
   `GtkIMContext`, `GdkEvent` and `gtk_widget_key_press_event_cb`'s `bool` result are the ones the
   next slice's definitions carry.  */
/* C 104-106: `#if GTK_CHECK_VERSION (3, 10, 0)` / `static void xg_widget_style_updated (GtkWidget
   *, gpointer);` / `#endif`.  The version's frozen verdict is C's own `false` (xterm.h 73-75), and
   the declaration is dropped either way (0.1-12); the definition is C 6732-6752, outside this
   slice.  */

/* C 108-125: `#ifndef HAVE_GTK3` - the GTK2 arm's five compatibility macros.  C 110-117 is
   `#ifdef HAVE_FREETYPE`'s three font-chooser renames (plus the `#undef GTK_FONT_CHOOSER` above
   them); C 119-124 are the two widget constructors.  Each keeps C's name and C's body; the GTK2
   functions they call are GTK2's and owed (the GTK section above).  */
#[cfg (all (feature = "use_gtk", not (feature = "have_gtk3"), feature = "have_freetype"))]
macro_rules! gtk_font_chooser_dialog_new {
  ($x:expr, $y:expr) => { gtk_font_selection_dialog_new ($x) };
}
/// C 113-114: `#undef GTK_FONT_CHOOSER` / `#define GTK_FONT_CHOOSER(x) GTK_FONT_SELECTION_DIALOG
/// (x)` - C's `#undef` has no Rust counterpart, so the port carries the second definition alone.
#[cfg (all (feature = "use_gtk", not (feature = "have_gtk3"), feature = "have_freetype"))]
macro_rules! GTK_FONT_CHOOSER {
  ($x:expr) => { ($x) as *mut GtkFontSelectionDialog };
}
#[cfg (all (feature = "use_gtk", not (feature = "have_gtk3"), feature = "have_freetype"))]
macro_rules! gtk_font_chooser_set_font {
  ($x:expr, $y:expr) => { gtk_font_selection_dialog_set_font_name ($x, $y) };
}
/// C 119-121: `#define gtk_box_new(ori, spacing) ((ori) == GTK_ORIENTATION_HORIZONTAL ?
/// gtk_hbox_new (FALSE, spacing) : gtk_vbox_new (FALSE, spacing))`
#[cfg (all (feature = "use_gtk", not (feature = "have_gtk3")))]
macro_rules! gtk_box_new {
  ($ori:expr, $spacing:expr) => {
    { if ($ori) == GTK_ORIENTATION_HORIZONTAL
        { gtk_hbox_new (FALSE, ($spacing)) }
      else { gtk_vbox_new (FALSE, ($spacing)) } }
  };
}
/// C 122-124: `#define gtk_scrollbar_new(ori, spacing) ((ori) == GTK_ORIENTATION_HORIZONTAL ?
/// gtk_hscrollbar_new (spacing) : gtk_vscrollbar_new (spacing))`
#[cfg (all (feature = "use_gtk", not (feature = "have_gtk3")))]
macro_rules! gtk_scrollbar_new {
  ($ori:expr, $spacing:expr) => {
    { if ($ori) == GTK_ORIENTATION_HORIZONTAL
        { gtk_hscrollbar_new (($spacing)) }
      else { gtk_vscrollbar_new (($spacing)) } }
  };
}

/// C 127: `#define XG_BIN_CHILD(x) gtk_bin_get_child (GTK_BIN (x))`
#[cfg (feature = "use_gtk")]
macro_rules! XG_BIN_CHILD {
  ($x:expr) => { gtk_bin_get_child (GTK_BIN! ($x)) };
}

/* C 129-130: `static void update_theme_scrollbar_width (void);` and the `_height` twin - forward
   declarations (definitions at C 4475 and C 4499, outside this slice), dropped per PORTING.md
   0.1-12.  */

/// C 132: `#define TB_INFO_KEY "xg_frame_tb_info"`
#[cfg (feature = "use_gtk")]
pub const TB_INFO_KEY: &core::ffi::CStr = c"xg_frame_tb_info";
/// C 133-140: `struct xg_frame_tb_info`.  C's record, whose `dir` member is GTK's
/// `GtkTextDirection` (above).
#[cfg (feature = "use_gtk")]
#[repr(C)]
pub struct xg_frame_tb_info
{
  pub last_tool_bar: Lisp_Object,   // C: `Lisp_Object last_tool_bar;`
  pub style: Lisp_Object,           // C: `Lisp_Object style;`
  pub n_last_items: c_int,          // C: `int n_last_items;`
  pub hmargin: c_int,               // C: `int hmargin, vmargin;`
  pub vmargin: c_int,
  pub dir: GtkTextDirection,        // C: `GtkTextDirection dir;`
}

/// C 143: `bool xg_gtk_initialized; /* Used to make sure xwidget calls are possible */` - a
/// non-`static` definition, so the port exports C's symbol (PORTING.md 0.2).
#[cfg (all (feature = "use_gtk", feature = "have_xwidgets"))]
#[unsafe(no_mangle)]
pub static mut xg_gtk_initialized: bool = false;

/* C 146: `static GtkWidget *xg_get_widget_from_map (ptrdiff_t idx, Display *dpy);` - a forward
   declaration (the definitions are C 4430/4449, outside this slice), dropped per PORTING.md
   0.1-12.  */

/* C 150: `#ifdef HAVE_GTK3` - the arm that runs to C 185's `#endif`.  It holds the four functions
   `G_DEFINE_TYPE` (C 94) registers, and `emacs_menu_bar_get_preferred_width`'s signature is the
   `GtkWidgetClass` member's (C 163 assigns it, C 173 calls it), so it is `unsafe extern "C" fn`.  */
#[cfg (all (feature = "use_gtk", feature = "have_gtk3"))]
unsafe fn emacs_menu_bar_init (menu_bar: *mut EmacsMenuBar)         // C 151-155
{
  return;
}

#[cfg (all (feature = "use_gtk", feature = "have_gtk3"))]
unsafe fn emacs_menu_bar_class_init (klass: *mut EmacsMenuBarClass)   // C 157-164
{
  let mut widget_class: *mut GtkWidgetClass;

  widget_class = GTK_WIDGET_CLASS! (klass);
  (*widget_class).get_preferred_width = Some (emacs_menu_bar_get_preferred_width);
}

#[cfg (all (feature = "use_gtk", feature = "have_gtk3"))]
unsafe extern "C" fn emacs_menu_bar_get_preferred_width (widget: *mut GtkWidget,
							 minimum: *mut gint,
							 natural: *mut gint)   // C 166-177
{
  let mut widget_class: *mut GtkWidgetClass;

  widget_class = GTK_WIDGET_CLASS! (emacs_menu_bar_parent_class);
  ((*widget_class).get_preferred_width.unwrap_unchecked ()) (widget, minimum, natural);

  if ! minimum.is_null ()
    { *minimum = 0; }
}

#[cfg (all (feature = "use_gtk", feature = "have_gtk3"))]
unsafe fn emacs_menu_bar_new () -> *mut GtkWidget       // C 179-183
{
  return GTK_WIDGET! (g_object_new (emacs_menu_bar_get_type (), std::ptr::null ()));
}

/* ----------------------------------------------------------------------------------------------
   The calls this slice makes whose declarations the mirrors do not carry yet (P-72 rule 4: the
   unit declares them at the use site and the ledger owes the move).  `min`/`max` follow the
   `src/w32term.rs` 1681-1687 treatment of the same pair; `INT_STRLEN_BOUND` follows
   `lib/strftime.rs` 542's (its mirror, `lib/include/intprops.rs`, keeps C's own text and is not
   compiled); `request_sigio`/`unrequest_sigio` are dispextern.h 3781-3782's; the rest are
   frame.h/lisp.h/xterm.h's, each with its line.  */
/// C: lisp.h 71-73: `#undef min` / `#define max(a, b) ((a) > (b) ? (a) : (b))` /
/// `#define min(a, b) ((a) < (b) ? (a) : (b))` - C 277's `min (scale, INT_MAX)` is the one use.
/// Each expands its argument twice, which the call site survives (a local and a literal).
#[cfg (feature = "use_gtk")]
macro_rules! max { ($a:expr, $b:expr) => { if ($a) > ($b) { $a } else { $b } }; }
#[cfg (feature = "use_gtk")]
macro_rules! min { ($a:expr, $b:expr) => { if ($a) < ($b) { $a } else { $b } }; }
/// C: intprops.h 88-90: `#define INT_STRLEN_BOUND(t)
/// (INT_BITS_STRLEN_BOUND (TYPE_WIDTH (t) - _GL_SIGNED_TYPE_OR_EXPR (t)) + _GL_SIGNED_TYPE_OR_EXPR
/// (t))`, i.e. `((sizeof (t) * CHAR_BIT - 1) * 146 + 484) / 485 + 1` for a signed type - the body
/// `lib/strftime.rs` 542 carries for `time_t`, here for `int` (C 1113's array bound).  C's own
/// `INT_STRLEN_BOUND (int)` spelling stays where the array is declared.
#[cfg (feature = "use_gtk")]
macro_rules! INT_STRLEN_BOUND {
  ($t:ty) => { ((core::mem::size_of::<$t> () * 8 - 1) * 146 + 484) / 485 + 1 };
}
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  /// C 245/251: `unrequest_sigio ();` / `request_sigio ();` (twice in each arm of
  /// `xg_display_open`)
  /// C: dispextern.h 3781-3782: `void request_sigio (void);` / `void unrequest_sigio (void);`
  pub fn request_sigio ();
  pub fn unrequest_sigio ();
  /// C 1161: `change_frame_size (f, width, height, false, true, false);`
  /// C: dispextern.h 3924: `void change_frame_size (struct frame *, int, int, bool, bool, bool);`
  pub fn change_frame_size (f: *mut frame, width: c_int, height: c_int, pretend: bool,
                            delay: bool, safe: bool);
  /// C 1160: `FRAME_RIF (f)->clear_under_internal_border (f);` - `FRAME_RIF` itself is
  /// `include/frame.rs`'s macro; the call site is C's member call.
  /// C 1253/1163: `cancel_mouse_face (f);`
  /// C: dispextern.h 3690: `extern void cancel_mouse_face (struct frame *);`
  pub fn cancel_mouse_face (f: *mut frame);
  /// C 521/529: `Lisp_Object specified_file = file_for_image (img->spec);` /
  /// `STRINGP (file = image_find_image_file (specified_file))`
  /// C: dispextern.h 3748: `extern Lisp_Object image_find_image_file (Lisp_Object);`
  pub fn image_find_image_file (file: Lisp_Object) -> Lisp_Object;
  /// C: frame.h 1511-1512: `extern void adjust_frame_size (struct frame *, int, int, int, bool,
  /// Lisp_Object);`
  pub fn adjust_frame_size (f: *mut frame, width: c_int, height: c_int, inhibit: c_int,
                            pretend: bool, parameter: Lisp_Object);
  /// C: frame.h 1844: `extern void gui_set_fullscreen (struct frame *, Lisp_Object, Lisp_Object);`
  pub fn gui_set_fullscreen (f: *mut frame, new_value: Lisp_Object, old_value: Lisp_Object);
  /// C 1280: `store_frame_param (f, Qfullscreen, fullscreen);`
  /// C: lisp.h 5117: `extern void store_frame_param (struct frame *, Lisp_Object, Lisp_Object);`
  pub fn store_frame_param (f: *mut frame, prop: Lisp_Object, val: Lisp_Object);
  /// C 1179: `Lisp_Object fullscreen = get_frame_param (f, Qfullscreen);`
  /// C: lisp.h 5120: `extern Lisp_Object get_frame_param (struct frame *, Lisp_Object);`
  pub fn get_frame_param (f: *mut frame, prop: Lisp_Object) -> Lisp_Object;
  /// C 1899: `x_wait_for_event (f, ConfigureNotify);` (C 1274 in this slice)
  /// C: xterm.h 1899: `extern void x_wait_for_event (struct frame *, int);`
  pub fn x_wait_for_event (f: *mut frame, event_type: c_int);
  /// C 792: `success_p = x_parse_color (f, buf, color) != 0;`
  /// C: xterm.h 391: `extern Status x_parse_color (struct frame *, const char *, XColor *);`
  pub fn x_parse_color (f: *mut frame, color_name: *const c_char,
                        color: *mut Emacs_Color) -> c_int;
  /// C 1238: `x_cr_update_surface_desired_size (f, width, height);`
  /// C: xterm.h 1812: `extern void x_cr_update_surface_desired_size (struct frame *, int, int);`
  pub fn x_cr_update_surface_desired_size (f: *mut frame, width: c_int, height: c_int);
}
/* C 1088/1094 (the `HAVE_PGTK` arm of `xg_set_geometry`), C 795 (the pgtk arm of
   `xg_check_special_colors`) and C 1132's `pgtk_parse_color`: `pgtkterm.h`'s two pixel
   measurements and its colour parser, reached in C through `"gtkutil.h"` 29's
   `#include "pgtkterm.h"`.  They now live in that header's mirror, `include/pgtkterm.rs` (P-90
   ③'s move-back; the edge above reaches it in this arm), so the unit's copies are gone.  */
/// C: frame.h 1515-1516: `extern void frame_size_history_extra (struct frame *, Lisp_Object, int,
/// int, int, int, int, int);` - C 1154/1166/1265/1287's four calls.
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  pub fn frame_size_history_extra (f: *mut frame, name: Lisp_Object,
                                   old_w: c_int, old_h: c_int, new_w: c_int, new_h: c_int,
                                   f_new_w: c_int, f_new_h: c_int);
}

/* C 187-190: the "Display handling functions" banner C 188-190 writes.  */

/* C 192-195: "Keep track of the default display, or NULL if there is none.  Emacs may close all
   its displays." and the object itself.  */
#[cfg (feature = "use_gtk")]
static mut gdpy_def: *mut GdkDisplay = std::ptr::null_mut ();   // C 195

/* C 197-199's comment, C 201-226's `xg_set_screen`.  */
#[cfg (feature = "use_gtk")]
unsafe fn xg_set_screen (w: *mut GtkWidget, f: *mut frame)   // C 201-226
{
  #[cfg (not (feature = "have_pgtk"))]
  {
    if FRAME_X_DISPLAY! (f) != DEFAULT_GDK_DISPLAY! ()
      {
        let gdpy: *mut GdkDisplay = gdk_x11_lookup_xdisplay (FRAME_X_DISPLAY! (f));
        let gscreen: *mut GdkScreen = gdk_display_get_default_screen (gdpy);

        if GTK_IS_MENU! (w)
          { gtk_menu_set_screen (GTK_MENU! (w), gscreen); }
        else
          { gtk_window_set_screen (GTK_WINDOW! (w), gscreen); }
      }
  }
  #[cfg (feature = "have_pgtk")]
  {
    if FRAME_X_DISPLAY! (f) != DEFAULT_GDK_DISPLAY! ()
      {
        let gscreen: *mut GdkScreen = gdk_display_get_default_screen (FRAME_X_DISPLAY! (f));

        if GTK_IS_MENU! (w)
          { gtk_menu_set_screen (GTK_MENU! (w), gscreen); }
        else
          { gtk_window_set_screen (GTK_WINDOW! (w), gscreen); }
      }
  }
}

/* C 229-234's comment, C 236-264.  The `#ifndef HAVE_PGTK` of C 237-241 splits the *declarator*,
   and the two bodies below C 246-250 and C 259-263 differ too, so each arm is its own `fn` - the
   `src/sysdep.rs` 4680/4959/5183 `system_process_attributes` shape for a C function whose whole
   signature and body are version-specific.  C's parameter names are kept in both arms (`dpy` in
   the X arm, `gdpy` in the pgtk one, which is what C's own two texts write).  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_display_open (display_name: *mut c_char, dpy: *mut *mut Display)
{                                                        // C 236-264, the `!HAVE_PGTK` arm
  let mut gdpy: *mut GdkDisplay;

  unrequest_sigio ();  /* See comment in x_display_ok, xterm.c.  */
  gdpy = gdk_display_open (display_name);
  request_sigio ();
  if gdpy_def.is_null () && ! gdpy.is_null ()
    {
      gdpy_def = gdpy;
      gdk_display_manager_set_default_display (gdk_display_manager_get (), gdpy);
    }

  *dpy = if ! gdpy.is_null () { GDK_DISPLAY_XDISPLAY! (gdpy) } else { std::ptr::null_mut () };
}
#[cfg (all (feature = "use_gtk", feature = "have_pgtk"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_display_open (display_name: *mut c_char, dpy: *mut *mut GdkDisplay)
{                                                        // C 236-264, the `HAVE_PGTK` arm
  let mut gdpy: *mut GdkDisplay;

  unrequest_sigio ();  /* See comment in x_display_ok, xterm.c.  */
  gdpy = gdk_display_open (if strlen (display_name) == 0 { std::ptr::null () }
                           else { display_name });
  request_sigio ();
  if gdpy_def.is_null () && ! gdpy.is_null ()
    {
      gdpy_def = gdpy;
      gdk_display_manager_set_default_display (gdk_display_manager_get (), gdpy);
    }

  *dpy = gdpy;
}

/* C 266: "Scaling/HiDPI functions.", C 267-282's `xg_get_gdk_scale`.  */
#[cfg (feature = "use_gtk")]
unsafe fn xg_get_gdk_scale () -> c_int   // C 267-282
{
  #[cfg (feature = "have_gtk3")]
  {
    let sscale: *const c_char = getenv (c"GDK_SCALE".as_ptr ());

    if ! sscale.is_null ()
      {
        let scale: c_long = atol (sscale);
        if 0 < scale
          { return min! (scale, INT_MAX as c_long) as c_int; }
      }
  }

  return 1;
}

#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_get_scale (f: *mut frame) -> c_int   // C 284-295
{
  #[cfg (feature = "have_pgtk")]
  { return 1; }
  #[cfg (feature = "have_gtk3")]
  {
    if ! FRAME_GTK_WIDGET! (f).is_null ()
      { return gtk_widget_get_scale_factor (FRAME_GTK_WIDGET! (f)); }
  }
  return xg_get_gdk_scale ();
}

/* C 297's comment, C 299-355's `xg_display_close` - the other function whose whole body C writes
   twice; C 306-330 is the X arm (`dpy`, the local `gdpy` and `dpyinfo->display`) and C 331-354 the
   pgtk one (the parameter *is* `gdpy`, and the loop tests `dpyinfo->gdpy`).  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_display_close (dpy: *mut Display)   // C 299-330
{
  let mut gdpy: *mut GdkDisplay = gdk_x11_lookup_xdisplay (dpy);

  /* If this is the default display, try to change it before closing.
     If there is no other display to use, gdpy_def is set to NULL, and
     the next call to xg_display_open resets the default display.  */
  if gdk_display_get_default () == gdpy
    {
      let mut dpyinfo: *mut x_display_info;
      let mut gdpy_new: *mut GdkDisplay = std::ptr::null_mut ();

      /* Find another display.  */
      dpyinfo = x_display_list;
      while ! dpyinfo.is_null ()
        {
          if (*dpyinfo).display != dpy
            {
              gdpy_new = gdk_x11_lookup_xdisplay ((*dpyinfo).display);
              gdk_display_manager_set_default_display (gdk_display_manager_get (), gdpy_new);
              break;
            }
          dpyinfo = (*dpyinfo).next;
        }
      gdpy_def = gdpy_new;
    }

  gdk_display_close (gdpy);
}
#[cfg (all (feature = "use_gtk", feature = "have_pgtk"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_display_close (gdpy: *mut GdkDisplay)   // C 331-354
{
  /* If this is the default display, try to change it before closing.
     If there is no other display to use, gdpy_def is set to NULL, and
     the next call to xg_display_open resets the default display.  */
  if gdk_display_get_default () == gdpy
    {
      let mut dpyinfo: *mut pgtk_display_info;
      let mut gdpy_new: *mut GdkDisplay = std::ptr::null_mut ();

      /* Find another display.  */
      dpyinfo = x_display_list as *mut pgtk_display_info;
      while ! dpyinfo.is_null ()
        {
          if (*dpyinfo).gdpy != gdpy
            {
              gdpy_new = (*dpyinfo).gdpy;
              gdk_display_manager_set_default_display (gdk_display_manager_get (), gdpy_new);
              break;
            }
          dpyinfo = (*dpyinfo).next;
        }
      gdpy_def = gdpy_new;
    }

  gdk_display_close (gdpy);
}

/* C 357-360's banner and C 362-363's comment, then C 365-376's `xg_create_default_cursor` - the
   third arm-specific signature (C's pgtk arm names the parameter `gdpy` and uses it directly).  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_create_default_cursor (dpy: *mut Display) -> *mut GdkCursor
{                                                        // C 365-376, the `!HAVE_PGTK` arm
  let gdpy: *mut GdkDisplay = gdk_x11_lookup_xdisplay (dpy);
  return gdk_cursor_new_for_display (gdpy, GDK_LEFT_PTR);
}
#[cfg (all (feature = "use_gtk", feature = "have_pgtk"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_create_default_cursor (gdpy: *mut GdkDisplay) -> *mut GdkCursor
{                                                        // C 365-376, the `HAVE_PGTK` arm
  return gdk_cursor_new_for_display (gdpy, GDK_LEFT_PTR);
}

/* C 378: `#ifndef HAVE_PGTK` - the arm that runs to C 478's `#endif /* !HAVE_PGTK */`.  Both of
   its items are below, C 379-380's comment and banner with the first.  */

/* Apply GMASK to GPIX and return a GdkPixbuf with an alpha channel.  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe fn xg_get_pixbuf_from_pix_and_mask (f: *mut frame, pix: Pixmap, mask: Pixmap)
  -> *mut GdkPixbuf                                        // C 381-426
{
  let mut icon_buf: *mut GdkPixbuf = std::ptr::null_mut ();
  let mut iunused: c_int = 0;
  let mut wunused: Window = 0;
  let mut width: c_uint = 0;
  let mut height: c_uint = 0;
  let mut depth: c_uint = 0;
  let mut uunused: c_uint = 0;

  if (*FRAME_DISPLAY_INFO! (f)).red_bits != 8
    { return std::ptr::null_mut (); }
  XGetGeometry (FRAME_X_DISPLAY! (f), pix, &raw mut wunused, &raw mut iunused, &raw mut iunused,
                &raw mut width, &raw mut height, &raw mut uunused, &raw mut depth);
  if depth != 24
    { return std::ptr::null_mut (); }
  let xim: *mut XImage = XGetImage (FRAME_X_DISPLAY! (f), pix, 0, 0, width, height,
                                    (! 0) as c_ulong, XYPixmap);
  if ! xim.is_null ()
    {
      let xmm: *mut XImage = if mask == 0
        { std::ptr::null_mut () }
        else
        { XGetImage (FRAME_X_DISPLAY! (f), mask, 0, 0, width, height, (! 0) as c_ulong, XYPixmap) };
      icon_buf = gdk_pixbuf_new (GDK_COLORSPACE_RGB, TRUE, 8, width as c_int, height as c_int);
      if ! icon_buf.is_null ()
	{
	  let mut pixels: *mut guchar = gdk_pixbuf_get_pixels (icon_buf);
	  let rowjunkwidth: c_int = gdk_pixbuf_get_rowstride (icon_buf) - (width as c_int) * 4;
	  let mut y: c_int = 0;
	  while y < height as c_int
	    {
	      let mut x: c_int = 0;
	      while x < width as c_int
		{
		  let rgb: c_ulong = XGetPixel (xim, x, y);
		  *pixels = ((rgb >> 16) & 255) as guchar;
		  pixels = pixels.add (1);
		  *pixels = ((rgb >> 8) & 255) as guchar;
		  pixels = pixels.add (1);
		  *pixels = (rgb & 255) as guchar;
		  pixels = pixels.add (1);
		  *pixels = (if ! xmm.is_null () && XGetPixel (xmm, x, y) == 0
			     { 0 } else { 255 }) as guchar;
		  pixels = pixels.add (1);
		  x += 1;
		}
	      y += 1;
	      pixels = pixels.offset (rowjunkwidth as isize);
	    }
	}

      if ! xmm.is_null ()
	{ XDestroyImage (xmm); }
      XDestroyImage (xim);
    }

  return icon_buf;
}

/* C 428-476: `#if defined USE_CAIRO && !defined HAVE_GTK3` - inside C 378's arm, so the gate is
   the pair's.  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk"),
            feature = "use_cairo", not (feature = "have_gtk3")))]
unsafe fn xg_get_pixbuf_from_surface (surface: *mut cairo_surface_t)
  -> *mut GdkPixbuf                                        // C 429-475
{
  let width: c_int = cairo_image_surface_get_width (surface);
  let height: c_int = cairo_image_surface_get_height (surface);
  let icon_buf: *mut GdkPixbuf = gdk_pixbuf_new (GDK_COLORSPACE_RGB, TRUE, 8, width, height);
  if ! icon_buf.is_null ()
    {
      let mut pixels: *mut guchar = gdk_pixbuf_get_pixels (icon_buf);
      let rowstride: c_int = gdk_pixbuf_get_rowstride (icon_buf);
      let icon_surface: *mut cairo_surface_t
	= cairo_image_surface_create_for_data (pixels, CAIRO_FORMAT_ARGB32, width, height,
					       rowstride);
      let cr: *mut cairo_t = cairo_create (icon_surface);
      cairo_surface_destroy (icon_surface);
      cairo_set_source_surface (cr, surface, 0 as c_double, 0 as c_double);
      cairo_set_operator (cr, CAIRO_OPERATOR_SOURCE);
      cairo_paint (cr);
      cairo_destroy (cr);

      let mut y: c_int = 0;
      while y < height
	{
	  let mut x: c_int = 0;
	  while x < width
	    {
	      let argb: guint32 = *((pixels as *mut guint32).offset (x as isize));
	      let alpha: c_int = (argb >> 24) as c_int;

	      if alpha == 0
		{ *((pixels as *mut guint32).offset (x as isize)) = 0; }
	      else
		{
		  let red: c_int = ((argb >> 16) & 0xff) as c_int;
		  let green: c_int = ((argb >> 8) & 0xff) as c_int;
		  let blue: c_int = (argb & 0xff) as c_int;

		  *pixels.offset ((x * 4) as isize) = (red * 0xff / alpha) as guchar;
		  *pixels.offset ((x * 4 + 1) as isize) = (green * 0xff / alpha) as guchar;
		  *pixels.offset ((x * 4 + 2) as isize) = (blue * 0xff / alpha) as guchar;
		  *pixels.offset ((x * 4 + 3) as isize) = alpha as guchar;
		}
	      x += 1;
	    }
	  pixels = pixels.offset (rowstride as isize);
	  y += 1;
	}
    }

  return icon_buf;
}

/* C 480-493.  */
#[cfg (feature = "use_gtk")]
unsafe fn file_for_image (image: Lisp_Object) -> Lisp_Object   // C 480-493
{
  let mut specified_file: Lisp_Object = Qnil ();
  let mut tail: Lisp_Object;

  tail = XCDR (image);
  while NILP (specified_file) && CONSP (tail) && CONSP (XCDR (tail))
    {
      if EQ (XCAR (tail), QCfile ())
	{ specified_file = XCAR (XCDR (tail)); }
      tail = XCDR (XCDR (tail));
    }

  return specified_file;
}

/* C 495-504's comment, C 506-595's `xg_get_image_for_pixmap`.  C 512-516's `#ifdef USE_CAIRO`
   declaration pair is carried as two pre-initialized bindings (PORTING.md 0.1-13).  */
#[cfg (feature = "use_gtk")]
unsafe fn xg_get_image_for_pixmap (f: *mut frame, img: *mut image, widget: *mut GtkWidget,
                                   mut old_widget: *mut GtkImage) -> *mut GtkWidget
                                                                   // C 506-595
{
  #[cfg (feature = "use_cairo")]
  let mut surface: *mut cairo_surface_t = std::ptr::null_mut ();
  #[cfg (not (feature = "use_cairo"))]
  let mut icon_buf: *mut GdkPixbuf = std::ptr::null_mut ();

  /* If we have a file, let GTK do all the image handling.
     This seems to be the only way to make insensitive and activated icons
     look good in all cases.  */
  let specified_file: Lisp_Object = file_for_image ((*img).spec);
  /* C's `Lisp_Object file;` is uninitialized and assigned inside C 528-529's condition; the port
     pre-initializes it (PORTING.md 0.1-13) and keeps C's assignment where C writes it.  */
  let mut file: Lisp_Object = std::ptr::null_mut ();

  /* We already loaded the image once before calling this
     function, so this only fails if the image file has been removed.
     In that case, use the pixmap already loaded.  */

  if STRINGP (specified_file)
      && { file = image_find_image_file (specified_file); STRINGP (file) }
    {
      let encoded_file: *mut c_char = SSDATA (ENCODE_FILE (file));
      if old_widget.is_null ()
        { old_widget = GTK_IMAGE! (gtk_image_new_from_file (encoded_file)); }
      else
        { gtk_image_set_from_file (old_widget, encoded_file); }

      return GTK_WIDGET! (old_widget);
    }

  /* No file, do the image handling ourselves.  This will look very bad
     on a monochrome display, and sometimes bad on all displays with
     certain themes.  */

  #[cfg (feature = "use_cairo")]
  {
    if cairo_pattern_get_type ((*img).cr_data as *mut cairo_pattern_t) == CAIRO_PATTERN_TYPE_SURFACE
      { cairo_pattern_get_surface ((*img).cr_data as *mut cairo_pattern_t, &raw mut surface); }
    else
      { surface = std::ptr::null_mut (); }

    if ! surface.is_null ()
      {
        #[cfg (feature = "have_gtk3")]
        {
          if old_widget.is_null ()
            { old_widget = GTK_IMAGE! (gtk_image_new_from_surface (surface)); }
          else
            { gtk_image_set_from_surface (old_widget, surface); }
        }
        #[cfg (not (feature = "have_gtk3"))]
        {
          let icon_buf: *mut GdkPixbuf = xg_get_pixbuf_from_surface (surface);

          if ! icon_buf.is_null ()
            {
              if old_widget.is_null ()
                { old_widget = GTK_IMAGE! (gtk_image_new_from_pixbuf (icon_buf)); }
              else
                { gtk_image_set_from_pixbuf (old_widget, icon_buf); }

              g_object_unref (G_OBJECT! (icon_buf) as gpointer);
            }
        }
      }
  }
  #[cfg (not (feature = "use_cairo"))]
  {
    /* This is a workaround to make icons look good on pseudo color
       displays.  Apparently GTK expects the images to have an alpha
       channel.  If they don't, insensitive and activated icons will
       look bad.  This workaround does not work on monochrome displays,
       and is strictly not needed on true color/static color displays (i.e.
       16 bits and higher).  But we do it anyway so we get a pixbuf that is
       not associated with the img->pixmap.  The img->pixmap may be removed
       by clearing the image cache and then the tool bar redraw fails, since
       Gtk+ assumes the pixmap is always there.  */
    icon_buf = xg_get_pixbuf_from_pix_and_mask (f, (*img).pixmap as Pixmap, (*img).mask as Pixmap);

    if ! icon_buf.is_null ()
      {
        if old_widget.is_null ()
          { old_widget = GTK_IMAGE! (gtk_image_new_from_pixbuf (icon_buf)); }
        else
          { gtk_image_set_from_pixbuf (old_widget, icon_buf); }

        g_object_unref (G_OBJECT! (icon_buf) as gpointer);
      }
  }

  return GTK_WIDGET! (old_widget);
}

/* C 597-600's comment, C 602-617's `xg_set_cursor`.  */
#[cfg (feature = "use_gtk")]
unsafe fn xg_set_cursor (w: *mut GtkWidget, cursor: *mut GdkCursor)   // C 602-617
{
  let window: *mut GdkWindow = gtk_widget_get_window (w);
  let mut children: *mut GList = gdk_window_peek_children (window);

  gdk_window_set_cursor (window, cursor);

  /* The scroll bar widget has more than one GDK window (had to look at
     the source to figure this out), and there is no way to set cursor
     on widgets in GTK.  So we must set the cursor for all GDK windows.
     Ditto for menus.  */

  while ! children.is_null ()
    {
      gdk_window_set_cursor (GDK_WINDOW! ((*children).data), cursor);
      children = g_list_next! (children);
    }
}

/* C 619's comment.  `xg_list_node` is `gtkutil.h` 52-56's record:

     typedef struct xg_list_node_
     {
       struct xg_list_node_ *prev;
       struct xg_list_node_ *next;
     } xg_list_node;

   whose mirror (`include/gtkutil.rs`) is a placeholder, so it stands here (P-72 rule 4; the move
   back is owed).  C 624/626/637/641/645-646 read both members.  */
/// C: gtkutil.h 52-56: `typedef struct xg_list_node_ { struct xg_list_node_ *prev; struct
/// xg_list_node_ *next; } xg_list_node;`
#[cfg (feature = "use_gtk")]
#[repr(C)]
pub struct xg_list_node
{
  pub prev: *mut xg_list_node,   // C: `struct xg_list_node_ *prev;`
  pub next: *mut xg_list_node,   // C: `struct xg_list_node_ *next;`
}

/* C 619's other comment, C 621-630's `xg_list_insert`.  */
#[cfg (feature = "use_gtk")]
unsafe fn xg_list_insert (list: *mut xg_list_node, node: *mut xg_list_node)   // C 621-630
{
  let list_start: *mut xg_list_node = (*list).next;

  if ! list_start.is_null ()
    { (*list_start).prev = node; }
  (*node).next = list_start;
  (*node).prev = std::ptr::null_mut ();
  (*list).next = node;
}

/* C 632's comment, C 634-648's `xg_list_remove`.  */
#[cfg (feature = "use_gtk")]
unsafe fn xg_list_remove (list: *mut xg_list_node, node: *mut xg_list_node)   // C 634-648
{
  let list_start: *mut xg_list_node = (*list).next;
  if node == list_start
    {
      (*list).next = (*node).next;
      if ! (*list).next.is_null ()
        { (*(*list).next).prev = std::ptr::null_mut (); }
    }
  else
    {
      (*(*node).prev).next = (*node).next;
      if ! (*node).next.is_null ()
        { (*(*node).next).prev = (*node).prev; }
    }
}

/* `atol` (C 275) and `strstr` (C 1028) are the two libc functions this slice names that no mirror
   carries: `lib/include/stdlib.rs` has `strtol` but not `atol`, and `lib/include/string.rs`
   (whose head says it keeps `strlen`/`strcmp`/`strchr`) has neither `strstr` nor the
   `lib/include/string.in.rs` 252 rename that is dead on the frozen target.  Both are declared here
   at the use site - the `src/xfns.rs` 210-218 shape - and `## Owed` records them.  */
/// C: stdlib.h: `long int atol (const char *nptr);` - C 275's `long scale = atol (sscale);`
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  pub fn atol (nptr: *const c_char) -> c_long;
}
/// C: string.h: `char *strstr (const char *haystack, const char *needle);` - C 1028's
/// `if (!strstr (msg, "visible children"))`
#[cfg (all (feature = "use_gtk", not (feature = "gtk_check_version_ge_3_22")))]
unsafe extern "C" {
  pub fn strstr (haystack: *const c_char, needle: *const c_char) -> *mut c_char;
}

/* gnulib's `<stdckdint.h>` `ckd_mul`/`ckd_add` as C 698-699 uses them: on the frozen target the
   header defines the names as clang's `__builtin_*_overflow` (P-15), whose port counterpart is the
   `overflowing_*` pair with a write-back.  The bodies are `src/coding.rs` 165-172's pair, which is
   the sibling copy of the same two gnulib names.  */
macro_rules! ckd_mul {
  ($dst:ident, $a:expr, $b:expr) => {{
    let (ckd_mul_value, ckd_mul_overflow) = ($a).overflowing_mul ($b);
    $dst = ckd_mul_value;
    ckd_mul_overflow
  }};
}
macro_rules! ckd_add {
  ($dst:ident, $a:expr, $b:expr) => {{
    let (ckd_add_value, ckd_add_overflow) = ($a).overflowing_add ($b);
    $dst = ckd_add_value;
    ckd_add_overflow
  }};
}

/* C 650-653's comment, C 655-729's `get_utf8_string`.  */
#[cfg (feature = "use_gtk")]
unsafe fn get_utf8_string (str: *const c_char) -> *mut c_char   // C 655-729
{
  let mut utf8_str: *mut c_char;

  if str.is_null ()
    { return std::ptr::null_mut (); }

  /* If not UTF-8, try current locale.  */
  if g_utf8_validate (str, -1, std::ptr::null_mut ()) == 0
    { utf8_str = g_locale_to_utf8 (str, -1, std::ptr::null_mut (), std::ptr::null_mut (),
				   std::ptr::null_mut ()); }
  else
    { return g_strdup (str); }

  if utf8_str.is_null ()
    {
      /* Probably some control characters in str.  Escape them. */
      let mut len: ptrdiff_t;
      let mut nr_bad: ptrdiff_t = 0;
      let mut bytes_read: gsize = 0;
      let mut bytes_written: gsize = 0;
      let mut p: *mut c_uchar = str as *mut c_uchar;
      let mut cp: *mut c_char;
      let mut up: *mut c_char;
      let mut err: *mut GError = std::ptr::null_mut ();

      loop
	{
	  cp = g_locale_to_utf8 (p as *mut c_char, -1, &raw mut bytes_read,
				 &raw mut bytes_written, &raw mut err);
	  if ! (cp.is_null () && (*err).code == G_CONVERT_ERROR_ILLEGAL_SEQUENCE)
	    { break; }
	  nr_bad += 1;
	  p = p.offset ((bytes_written + 1) as isize);
	  g_error_free (err);
	  err = std::ptr::null_mut ();
	}

      if ! err.is_null ()
        { g_error_free (err); err = std::ptr::null_mut (); }
      if ! cp.is_null ()
        { g_free (cp as gpointer); }

      len = strlen (str) as ptrdiff_t;
      let mut alloc: ptrdiff_t = 0;
      if ckd_mul! (alloc, nr_bad, 4)
	  || ckd_add! (alloc, alloc, len + 1)
	  || SIZE_MAX < alloc as usize
	{ memory_full_up (); }
      utf8_str = xmalloc (alloc as usize) as *mut c_char;
      up = utf8_str;
      p = str as *mut c_uchar;

      loop
	{
	  cp = g_locale_to_utf8 (p as *mut c_char, -1, &raw mut bytes_read,
				 &raw mut bytes_written, &raw mut err);
	  if ! (cp.is_null () && (*err).code == G_CONVERT_ERROR_ILLEGAL_SEQUENCE)
	    { break; }
	  memcpy (up as *mut c_void, p as *const c_void, bytes_written as usize);
	  up = up.offset (bytes_written as isize);
	  up = up.offset (sprintf (up, c"\\%03o".as_ptr (),
				   *p.offset (bytes_written as isize) as c_int) as isize);
	  p = p.offset ((bytes_written + 1) as isize);
	  g_error_free (err);
	  err = std::ptr::null_mut ();
	}

      if ! cp.is_null ()
        { strcpy (up, cp); g_free (cp as gpointer); }
      if ! err.is_null ()
        { g_error_free (err); err = std::ptr::null_mut (); }
    }
  return utf8_str;
}

/* C 731-733's comment, C 735-810's `xg_check_special_colors`.  C 743-753's `#ifdef HAVE_GTK3`
   declaration pairs are below inside each arm (the GTK2 arm's two names are the ones GTK2's header
   owns; see the GTK section).  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_check_special_colors (mut f: *mut frame,
						  color_name: *const c_char,
						  color: *mut Emacs_Color) -> bool
{                                                        // C 735-810
  let mut success_p: bool;
  let mut get_bg: bool;
  let mut get_fg: bool;
  #[cfg (feature = "have_gtk3")]
  let mut gsty: *mut GtkStyleContext;
  #[cfg (not (feature = "have_gtk3"))]
  let mut gsty: *mut GtkStyle;
  #[cfg (feature = "have_gtk3")]
  let mut col: GdkRGBA = GdkRGBA { red: 0.0, green: 0.0, blue: 0.0, alpha: 0.0 };
  #[cfg (feature = "have_gtk3")]
  let mut buf: [c_char; b"rgb://rrrr/gggg/bbbb".len () + 1]
    = [0; b"rgb://rrrr/gggg/bbbb".len () + 1];
  #[cfg (feature = "have_gtk3")]
  let mut state: c_int;
  #[cfg (feature = "have_gtk3")]
  let mut c: *mut GdkRGBA = std::ptr::null_mut ();
  #[cfg (feature = "have_gtk3")]
  let mut r: c_ushort;
  #[cfg (feature = "have_gtk3")]
  let mut g: c_ushort;
  #[cfg (feature = "have_gtk3")]
  let mut b: c_ushort;
  #[cfg (not (feature = "have_gtk3"))]
  let mut grgb: *mut GdkColor;

  get_bg = strcmp (c"gtk_selection_bg_color".as_ptr (), color_name) == 0;
  get_fg = ! get_bg && strcmp (c"gtk_selection_fg_color".as_ptr (), color_name) == 0;
  success_p = false;

  #[cfg (feature = "have_pgtk")]
  {
    while ! FRAME_PARENT_FRAME (f).is_null ()
      { f = FRAME_PARENT_FRAME (f); }
  }

  if FRAME_GTK_WIDGET! (f).is_null () || ! (get_bg || get_fg)
    { return success_p; }

  block_input ();
  #[cfg (feature = "have_gtk3")]
  {
    gsty = gtk_widget_get_style_context (FRAME_GTK_OUTER_WIDGET! (f));
    state = GTK_STATE_FLAG_SELECTED | GTK_STATE_FLAG_FOCUSED;

    if get_fg
      { gtk_style_context_get_color (gsty, state, &raw mut col); }
    else
      {
	/* FIXME: Retrieving the background color is deprecated in
	   GTK+ 3.16.  New versions of GTK+ don't use the concept of a
	   single background color any more, so we shouldn't query for
	   it.  */
	gtk_style_context_get (gsty, state, GTK_STYLE_PROPERTY_BACKGROUND_COLOR, &raw mut c,
			       std::ptr::null_mut () as *mut c_void);
	col = *c;
	gdk_rgba_free (c);
      }

    r = (col.red * 65535.0) as c_ushort;
    g = (col.green * 65535.0) as c_ushort;
    b = (col.blue * 65535.0) as c_ushort;
    #[cfg (not (feature = "have_pgtk"))]
    {
      sprintf (buf.as_mut_ptr (), c"rgb:%04x/%04x/%04x".as_ptr (), r as c_int, g as c_int,
	       b as c_int);
      success_p = x_parse_color (f, buf.as_ptr (), color) != 0;
    }
    #[cfg (feature = "have_pgtk")]
    {
      sprintf (buf.as_mut_ptr (), c"#%04x%04x%04x".as_ptr (), r as c_int, g as c_int,
	       b as c_int);
      success_p = pgtk_parse_color (f, buf.as_ptr (), color) != 0;
    }
  }
  #[cfg (not (feature = "have_gtk3"))]
  {
    gsty = gtk_widget_get_style (FRAME_GTK_WIDGET! (f));
    grgb = if get_bg
      { std::ptr::addr_of_mut! ((*gsty).bg[GTK_STATE_SELECTED as usize]) }
      else
      { std::ptr::addr_of_mut! ((*gsty).fg[GTK_STATE_SELECTED as usize]) };

    (*color).red = (*grgb).red;
    (*color).green = (*grgb).green;
    (*color).blue = (*grgb).blue;
    (*color).pixel = (*grgb).pixel as c_ulong;
    success_p = true;
  }
  unblock_input ();
  return success_p;
}

/* C 812-816: the "Tooltips" banner.  */
/* C 818: `#ifndef HAVE_PGTK` - the arm that runs to C 994's `#else  /* HAVE_PGTK */`; C 820-822's
   comment comes with the first item below.  */

/* Gtk+ calls this callback when the parent of our tooltip dummy changes.
   We use that to pop down the tooltip.  This happens if Gtk+ for some
   reason wants to change or hide the tooltip.  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" fn hierarchy_ch_cb (widget: *mut GtkWidget, previous_toplevel: *mut GtkWidget,
				      user_data: gpointer)             // C 824-835
{
  let f: *mut frame = user_data as *mut frame;
  let x: *mut xp_output = (*f).output_data.x as *mut xp_output;
  let top: *mut GtkWidget = gtk_widget_get_toplevel ((*x).ttip_lbl);

  if top.is_null () || ! GTK_IS_WINDOW! (top)
    { gtk_widget_hide (previous_toplevel); }
}

/* Callback called when Gtk+ thinks a tooltip should be displayed.
   We use it to get the tooltip window and the tooltip widget so
   we can manipulate the ourselves.

   Return FALSE ensures that the tooltip is not shown.  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" fn qttip_cb (widget: *mut GtkWidget, xpos: gint, ypos: gint,
			       keyboard_mode: gboolean, tooltip: *mut GtkTooltip,
			       user_data: gpointer) -> gboolean          // C 843-888
{
  let f: *mut frame = user_data as *mut frame;
  let x: *mut xp_output = (*f).output_data.x as *mut xp_output;
  if (*x).ttip_widget.is_null ()
    {
      let mut p: *mut GtkWidget;
      let mut list: *mut GList;
      let mut iter: *mut GList;

      g_object_set (G_OBJECT! (widget) as gpointer, c"has-tooltip".as_ptr (), FALSE,
		    std::ptr::null_mut () as *mut c_void);
      (*x).ttip_widget = tooltip;
      g_object_ref (G_OBJECT! (tooltip) as gpointer);
      (*x).ttip_lbl = gtk_label_new (c"".as_ptr ());
      g_object_ref (G_OBJECT! ((*x).ttip_lbl) as gpointer);
      gtk_tooltip_set_custom (tooltip, (*x).ttip_lbl);
      (*x).ttip_window = GTK_WINDOW! (gtk_widget_get_toplevel ((*x).ttip_lbl));

      /* Change stupid Gtk+ default line wrapping.  */
      p = gtk_widget_get_parent ((*x).ttip_lbl);
      list = gtk_container_get_children (GTK_CONTAINER! (p));
      iter = list;
      while ! iter.is_null ()
	{
	  let w: *mut GtkWidget = GTK_WIDGET! ((*iter).data);
	  if GTK_IS_LABEL! (w)
	    { gtk_label_set_line_wrap (GTK_LABEL! (w), FALSE); }
	  iter = g_list_next! (iter);
	}
      g_list_free (list);

      /* ATK needs an empty title for some reason.  */
      gtk_window_set_title ((*x).ttip_window, c"".as_ptr ());
      /* Realize so we can safely get screen later on.  */
      gtk_widget_realize (GTK_WIDGET! ((*x).ttip_window));
      gtk_widget_realize ((*x).ttip_lbl);

      g_signal_connect! ((*x).ttip_lbl, c"hierarchy-changed".as_ptr (), hierarchy_ch_cb,
			 f as gpointer);
    }

  return FALSE;
}

/* Prepare a tooltip to be shown, i.e. calculate WIDTH and HEIGHT.
   Return true if a system tooltip is available.  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_prepare_tooltip (f: *mut frame, string: Lisp_Object,
					     width: *mut c_int, height: *mut c_int) -> bool
{                                                        // C 893-942
  let x: *mut xp_output = (*f).output_data.x as *mut xp_output;
  let mut widget: *mut GtkWidget;
  let mut gwin: *mut GdkWindow;
  let mut screen: *mut GdkScreen;
  let mut settings: *mut GtkSettings;
  let mut tt_enabled: gboolean = TRUE;
  let mut req: GtkRequisition = GtkRequisition { width: 0, height: 0 };
  let mut encoded_string: Lisp_Object;

  if (*x).ttip_lbl.is_null ()
    { return false; }

  block_input ();
  encoded_string = ENCODE_UTF_8 (string);
  widget = GTK_WIDGET! ((*x).ttip_lbl);
  gwin = gtk_widget_get_window (GTK_WIDGET! ((*x).ttip_window));
  screen = gdk_window_get_screen (gwin);
  settings = gtk_settings_get_for_screen (screen);
  g_object_get (settings as gpointer, c"gtk-enable-tooltips".as_ptr (),
		&raw mut tt_enabled, std::ptr::null_mut () as *mut c_void);
  if tt_enabled != 0
    {
      g_object_set (settings as gpointer, c"gtk-enable-tooltips".as_ptr (), FALSE,
		    std::ptr::null_mut () as *mut c_void);
      /* Record that we disabled it so it can be enabled again.  */
      g_object_set_data (G_OBJECT! ((*x).ttip_window), c"restore-tt".as_ptr (),
			 f as gpointer);
    }

  /* Prevent Gtk+ from hiding tooltip on mouse move and such.  */
  g_object_set_data (G_OBJECT! (gtk_widget_get_display (GTK_WIDGET! ((*x).ttip_window))),
		     c"gdk-display-current-tooltip".as_ptr (), std::ptr::null_mut ());

  /* Put our dummy widget in so we can get callbacks for unrealize and
     hierarchy-changed.  */
  gtk_tooltip_set_custom ((*x).ttip_widget, widget);
  gtk_tooltip_set_text ((*x).ttip_widget, SSDATA (encoded_string));
  gtk_widget_get_preferred_size (GTK_WIDGET! ((*x).ttip_window), std::ptr::null_mut (),
				 &raw mut req);
  if ! width.is_null ()
    { *width = req.width; }
  if ! height.is_null ()
    { *height = req.height; }

  unblock_input ();

  return true;
}

/* Show the tooltip at ROOT_X and ROOT_Y.
   xg_prepare_tooltip must have been called before this function.  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_show_tooltip (f: *mut frame, root_x: c_int, root_y: c_int)
{                                                        // C 947-965
  let x: *mut xp_output = (*f).output_data.x as *mut xp_output;
  if ! (*x).ttip_window.is_null ()
    {
      block_input ();
      gtk_window_move ((*x).ttip_window, root_x / xg_get_scale (f),
		       root_y / xg_get_scale (f));
      gtk_widget_show (GTK_WIDGET! ((*x).ttip_window));
      unblock_input ();
    }
}

/* Hide tooltip if shown.  Do nothing if not shown.
   Return true if tip was hidden, false if not (i.e. not using
   system tooltips).  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_hide_tooltip (f: *mut frame) -> bool   // C 971-992
{
  if ! (*((*f).output_data.x as *mut xp_output)).ttip_window.is_null ()
    {
      let win: *mut GtkWindow = (*((*f).output_data.x as *mut xp_output)).ttip_window;
      block_input ();
      gtk_widget_hide (GTK_WIDGET! (win));

      if ! g_object_get_data (G_OBJECT! (win), c"restore-tt".as_ptr ()).is_null ()
	{
	  let gwin: *mut GdkWindow = gtk_widget_get_window (GTK_WIDGET! (win));
	  let screen: *mut GdkScreen = gdk_window_get_screen (gwin);
	  let settings: *mut GtkSettings = gtk_settings_get_for_screen (screen);
	  g_object_set (settings as gpointer, c"gtk-enable-tooltips".as_ptr (), TRUE,
			std::ptr::null_mut () as *mut c_void);
	}
      unblock_input ();

      return true;
    }
  return false;
}

/* C 994's `#else  /* HAVE_PGTK */` arm.  Its two entry points have *different signatures* from
   the arm above (C 996-1006's `xg_show_tooltip` takes the string and no coordinates), so each is
   its own `fn` - the `src/sysdep.rs` shape again.  */
#[cfg (all (feature = "use_gtk", feature = "have_pgtk"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_show_tooltip (f: *mut frame, string: Lisp_Object)   // C 996-1006
{
  let encoded_string: Lisp_Object = ENCODE_UTF_8 (string);
  gtk_widget_set_tooltip_text (if ! FRAME_GTK_OUTER_WIDGET! (f).is_null ()
			       { FRAME_GTK_OUTER_WIDGET! (f) }
			       else { FRAME_GTK_WIDGET! (f) },
			       SSDATA (encoded_string));
}

#[cfg (all (feature = "use_gtk", feature = "have_pgtk"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_hide_tooltip (f: *mut frame) -> bool   // C 1008-1016
{
  if ! FRAME_GTK_OUTER_WIDGET! (f).is_null ()
    { gtk_widget_set_tooltip_text (FRAME_GTK_OUTER_WIDGET! (f), std::ptr::null ()); }
  gtk_widget_set_tooltip_text (FRAME_GTK_WIDGET! (f), std::ptr::null ());
  return true;
}

/* C 1017-1021's banner and C 1023's `#if ! GTK_CHECK_VERSION (3, 22, 0)`.  */
#[cfg (all (feature = "use_gtk", not (feature = "gtk_check_version_ge_3_22")))]
unsafe extern "C" fn my_log_handler (log_domain: *const gchar, log_level: GLogLevelFlags,
				      msg: *const gchar,
				      user_data: gpointer)   // C 1024-1030
{
  if strstr (msg, c"visible children".as_ptr ()).is_null ()
    { fprintf (stderr, c"XX %s-WARNING **: %s\n".as_ptr (), log_domain, msg); }
}

/* C 1033: `#if defined HAVE_GTK3 && defined HAVE_XINPUT2`.  */
#[cfg (all (feature = "use_gtk", feature = "have_gtk3", feature = "have_xinput2"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_is_menu_window (dpy: *mut Display, wdesc: Window) -> bool
{                                                        // C 1034-1051
  let gwdesc: *mut GtkWidget = xg_win_to_widget (dpy, wdesc);

  if GTK_IS_WINDOW! (gwdesc)
    {
      let fw: *mut GtkWidget = gtk_bin_get_child (GTK_BIN! (gwdesc));
      if GTK_IS_MENU! (fw)
	{
	  let parent: *mut GtkWidget
	    = gtk_menu_shell_get_parent_shell (GTK_MENU_SHELL! (fw));
	  return GTK_IS_MENU_BAR! (parent);
	}
    }

  return false;
}

/* C 1054-1057's comment, C 1059-1139's `xg_set_geometry`.

   C 1065's `#if ! GTK_CHECK_VERSION (3, 22, 0)` opens *inside* the block C 1063 opens and its
   `#endif` (C 1104) closes after C 1066's `if (x_gtk_use_window_move)` body: an older GTK takes
   C 1066's `if` with C 1106-1136's `else` arm, a GTK >= 3.22 takes C 1069-1103's statements alone.
   C's statements appear once in C's text, so the port keeps one copy of them and puts the two
   features on the *arm chooser* (`take_body`), C's `if`/`else` and both bodies following in C's
   order - the one `## Deviations` entry this shape needs.  */
/* C 1076/1082's two callees, declared at this unit's own use site (P-72 rule 4): their definition
   is `src/xterm.rs`'s C 18481-18497 pair, which landed after this unit, and `include/gtk.rs`'s
   copy of the pair had to go with it - this unit and that one both include the mirror, so a copy
   there is `E0428 the name ... is defined multiple times` in every `use_gtk` arm (the
   `include/frame.rs` 45-50 rule).  The parameter keeps the P-55 stand-in `*mut c_void`, because
   C 1076/1082's call sites cast (the `include/xsettings.rs` 12-14 reading of the same pair).  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" {
  /// C: xterm.h 1863: `extern int x_display_pixel_height (struct x_display_info *);`
  pub fn x_display_pixel_height (dpyinfo: *mut c_void) -> c_int;
  /// C: xterm.h 1864: `extern int x_display_pixel_width (struct x_display_info *);`
  pub fn x_display_pixel_width (dpyinfo: *mut c_void) -> c_int;
}
#[cfg (feature = "use_gtk")]
unsafe fn xg_set_geometry (f: *mut frame)                // C 1059-1139
{
  if ((*f).size_hint_flags as c_long & (USPosition | PPosition)) != 0
    {
      let scale: c_int = xg_get_scale (f);
      #[cfg (not (feature = "gtk_check_version_ge_3_22"))]
      let take_body: bool = x_gtk_use_window_move;
      #[cfg (feature = "gtk_check_version_ge_3_22")]
      let take_body: bool = true;

      if take_body
	{
	  /* Handle negative positions without consulting
	     gtk_window_parse_geometry (Bug#25851).  The position will
	     be off by scrollbar width + window manager decorations.  */
	  #[cfg (not (feature = "have_pgtk"))]
	  {
	    if ((*f).size_hint_flags & XNegative) != 0
	      { (*f).left_pos = ((if ! FRAME_PARENT_FRAME (f).is_null ()
				     { FRAME_PIXEL_WIDTH (FRAME_PARENT_FRAME (f)) }
				   else
				     { x_display_pixel_width (FRAME_DISPLAY_INFO! (f) as *mut c_void) })
				  - FRAME_PIXEL_WIDTH (f) + (*f).left_pos); }

	    if ((*f).size_hint_flags & YNegative) != 0
	      { (*f).top_pos = ((if ! FRAME_PARENT_FRAME (f).is_null ()
				    { FRAME_PIXEL_HEIGHT (FRAME_PARENT_FRAME (f)) }
				  else
				    { x_display_pixel_height (FRAME_DISPLAY_INFO! (f) as *mut c_void) })
				 - FRAME_PIXEL_HEIGHT (f) + (*f).top_pos); }
	  }
	  #[cfg (feature = "have_pgtk")]
	  {
	    if ((*f).size_hint_flags & XNegative) != 0
	      { (*f).left_pos = ((if ! FRAME_PARENT_FRAME (f).is_null ()
				     { FRAME_PIXEL_WIDTH (FRAME_PARENT_FRAME (f)) }
				   else
				     { pgtk_display_pixel_width (FRAME_DISPLAY_INFO! (f)
								 as *mut pgtk_display_info) })
				  - FRAME_PIXEL_WIDTH (f) + (*f).left_pos); }

	    if ((*f).size_hint_flags & YNegative) != 0
	      { (*f).top_pos = ((if ! FRAME_PARENT_FRAME (f).is_null ()
				    { FRAME_PIXEL_HEIGHT (FRAME_PARENT_FRAME (f)) }
				  else
				    { pgtk_display_pixel_height (FRAME_DISPLAY_INFO! (f)
								 as *mut pgtk_display_info) })
				 - FRAME_PIXEL_HEIGHT (f) + (*f).top_pos); }
	  }

	  /* GTK works in scaled pixels, so convert from X pixels.  */
	  gtk_window_move (GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f)),
			   (*f).left_pos / scale, (*f).top_pos / scale);

	  /* Reset size hint flags.  */
	  (*f).size_hint_flags &= ! (XNegative | YNegative);
	}
      /* C 1106-1136: the `else` arm an older GTK reaches (C 1105's `}` and C 1136's `}` are C's
	 own braces around it).  */
      else
	{
	  #[cfg (not (feature = "gtk_check_version_ge_3_22"))]
	  {
	    /* GTK works in scaled pixels, so convert from X pixels.  */
	    let mut left: c_int = (*f).left_pos / scale;
	    let xneg: c_int = (*f).size_hint_flags & XNegative;
	    let mut top: c_int = (*f).top_pos / scale;
	    let yneg: c_int = (*f).size_hint_flags & YNegative;
	    /* C 1113: `char geom_str[sizeof "=x--" + 4 * INT_STRLEN_BOUND (int)];` */
	    let mut geom_str: [c_char; b"=x--".len () + 1 + 4 * INT_STRLEN_BOUND! (c_int)]
	      = [0; b"=x--".len () + 1 + 4 * INT_STRLEN_BOUND! (c_int)];
	    let mut id: guint;

	    if xneg != 0
	      { left = - left; }
	    if yneg != 0
	      { top = - top; }

	    sprintf (geom_str.as_mut_ptr (), c"=%dx%d%c%d%c%d".as_ptr (),
		     FRAME_PIXEL_WIDTH (f),
		     FRAME_PIXEL_HEIGHT (f),
		     (if xneg != 0 { b'-' } else { b'+' }) as c_int, left,
		     (if yneg != 0 { b'-' } else { b'+' }) as c_int, top);

	    /* Silence warning about visible children.  */
	    id = g_log_set_handler (c"Gtk".as_ptr (),
				    G_LOG_LEVEL_WARNING | G_LOG_FLAG_FATAL | G_LOG_FLAG_RECURSION,
				    Some (my_log_handler), std::ptr::null_mut ());

	    if gtk_window_parse_geometry (GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f)),
					  geom_str.as_ptr ()) == 0
	      { fprintf (stderr, c"Failed to parse: '%s'\n".as_ptr (), geom_str.as_ptr ()); }

	    g_log_remove_handler (c"Gtk".as_ptr (), id);
	  }
	}
    }
}

/** Function to handle resize of native frame F to WIDTH and HEIGHT
    pixels after we got a ConfigureNotify event.  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_frame_resized (f: *mut frame, width: c_int, height: c_int)
{                                                        // C 1143-1172
  /* Ignore case where size of native rectangle didn't change.  */
  if width != FRAME_PIXEL_WIDTH (f)
      || height != FRAME_PIXEL_HEIGHT (f)
      || ((*f).new_size_p
	  && (((*f).new_width >= 0 && width != (*f).new_width)
	      || ((*f).new_height >= 0 && height != (*f).new_height)))
    {
      if CONSP (frame_size_history)
	{ frame_size_history_extra
	    (f, build_string (c"xg_frame_resized, changed".as_ptr ()),
	     FRAME_PIXEL_WIDTH (f), FRAME_PIXEL_HEIGHT (f), width, height,
	     if (*f).new_size_p { (*f).new_width } else { -1 },
	     if (*f).new_size_p { (*f).new_height } else { -1 }); }

      (*(FRAME_RIF! (f) as *mut redisplay_interface)).clear_under_internal_border
	.unwrap_unchecked () (f as *mut c_void);
      change_frame_size (f, width, height, false, true, false);
      SET_FRAME_GARBAGED! (f);
      cancel_mouse_face (f);
    }
  else if CONSP (frame_size_history)
    { frame_size_history_extra
	(f, build_string (c"xg_frame_resized, unchanged".as_ptr ()),
	 FRAME_PIXEL_WIDTH (f), FRAME_PIXEL_HEIGHT (f), width, height,
	 if (*f).new_size_p { (*f).new_width } else { -1 },
	 if (*f).new_size_p { (*f).new_height } else { -1 }); }

}

/** Resize the outer window of frame F.  WIDTH and HEIGHT are the new
    native pixel sizes of F.  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_frame_set_char_size (f: *mut frame, mut width: c_int,
						  mut height: c_int)
{                                                        // C 1176-1296
  let mut fullscreen: Lisp_Object = get_frame_param (f, Qfullscreen ());
  let mut gwidth: gint = 0;
  let mut gheight: gint = 0;
  let mut outer_height: c_int
    = height + FRAME_TOOLBAR_HEIGHT! (f) + FRAME_MENUBAR_HEIGHT! (f);
  let mut outer_width: c_int = width + FRAME_TOOLBAR_WIDTH! (f);
  let scale: c_int = xg_get_scale (f);

  #[cfg (not (feature = "have_pgtk"))]
  {
    gtk_window_get_size (GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f)), &raw mut gwidth,
			 &raw mut gheight);
  }
  #[cfg (feature = "have_pgtk")]
  {
    if ! FRAME_GTK_OUTER_WIDGET! (f).is_null ()
      {
	gtk_window_get_size (GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f)), &raw mut gwidth,
			     &raw mut gheight);
      }
    else
      {
	let mut alloc: GtkAllocation = GtkAllocation { x: 0, y: 0, width: 0, height: 0 };
	gtk_widget_get_allocation (FRAME_GTK_WIDGET! (f), &raw mut alloc);
	gwidth = alloc.width;
	gheight = alloc.height;
      }
  }

  outer_height /= scale;
  outer_width /= scale;
  height = height / scale * scale;
  width = width / scale * scale;

  xg_wm_set_size_hint (f, 0, false);

  /* Resize the top level widget so rows and columns remain constant.

     When the frame is fullheight and we only want to change the width
     or it is fullwidth and we only want to change the height we should
     be able to preserve the fullscreen property.  However, due to the
     fact that we have to send a resize request anyway, the window
     manager will abolish it.  At least the respective size should
     remain unchanged but giving the frame back its normal size will
     be broken ... */
  if EQ (fullscreen, Qfullwidth ()) && width == FRAME_PIXEL_WIDTH (f)
    { outer_width = gwidth; }
  else if EQ (fullscreen, Qfullheight ()) && height == FRAME_PIXEL_HEIGHT (f)
    { outer_height = gheight; }
  else
    { fullscreen = Qnil (); }

  #[cfg (not (feature = "have_pgtk"))]
  {
    if ! FRAME_PARENT_FRAME (f).is_null ()
      {
	/* Send the resize request immediately.  */
	gdk_window_resize (gtk_widget_get_window (FRAME_GTK_OUTER_WIDGET! (f)),
			   outer_width, outer_height);
	/* Resize all inner widgets and Cairo surface right away so the
	   next redisplay drawing isn't clipped to the old size.  */
	let mut alloc: GtkAllocation = GtkAllocation { x: 0, y: 0, width: outer_width,
						       height: outer_height };
	gtk_widget_size_allocate (FRAME_GTK_OUTER_WIDGET! (f), &raw mut alloc);
	#[cfg (feature = "use_cairo")]
	{ x_cr_update_surface_desired_size (f, width, height); }
      }
    gtk_window_resize (GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f)), outer_width, outer_height);
  }
  #[cfg (feature = "have_pgtk")]
  {
    if ! FRAME_GTK_OUTER_WIDGET! (f).is_null ()
      { gtk_window_resize (GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f)), outer_width,
			   outer_height); }
    else				/* PGTK child frame.  */
      { gtk_widget_set_size_request (FRAME_GTK_WIDGET! (f), outer_width, outer_height); }
  }

  SET_FRAME_GARBAGED! (f);
  cancel_mouse_face (f);

  /* We can not call change_frame_size for a mapped frame,
     we can not set pixel width/height either.  The window manager may
     override our resize request, XMonad does this all the time.
     The best we can do is try to sync, so lisp code sees the updated
     size as fast as possible.
     For unmapped windows, we can set rows/cols.  When
     the frame is mapped again we will (hopefully) get the correct size.  */
  if FRAME_VISIBLE_P (f) && FRAME_PARENT_FRAME (f).is_null ()
    {
      if CONSP (frame_size_history)
	{ frame_size_history_extra
	    (f, build_string (c"xg_frame_set_char_size, visible".as_ptr ()),
	     FRAME_PIXEL_WIDTH (f), FRAME_PIXEL_HEIGHT (f), width, height,
	     (*f).new_width, (*f).new_height); }

      /* Must call this to flush out events */
      gtk_events_pending ();
      gdk_flush ();
      #[cfg (not (feature = "have_pgtk"))]
      { x_wait_for_event (f, ConfigureNotify); }

      if ! NILP (fullscreen)
	/* Try to restore fullscreen state.  */
	{
	  store_frame_param (f, Qfullscreen (), fullscreen);
	  gui_set_fullscreen (f, fullscreen, fullscreen);
	}
    }
  else
    {
      if CONSP (frame_size_history)
	{ frame_size_history_extra
	    (f, build_string (c"xg_frame_set_char_size, invisible".as_ptr ()),
	     FRAME_PIXEL_WIDTH (f), FRAME_PIXEL_HEIGHT (f), width, height,
	     (*f).new_width, (*f).new_height); }

      adjust_frame_size (f, FRAME_PIXEL_TO_TEXT_WIDTH (f, width),
			 FRAME_PIXEL_TO_TEXT_HEIGHT (f, height),
			 5, false, Qxg_frame_set_char_size ());
    }
}
/* ============================================================================================== */

/* The C-side names the second slice's text uses that the mirrors do not carry yet (P-72
   rule 4: the unit declares them at the use site and the ledger owes the move).  */
/// C: frame.h 1840: `#define EMACS_CLASS "Emacs"` - C 1650/1855 pass it to `gtk_widget_set_name`.
/// `include/frame.rs` does not carry it, so it stands here; `## Owed` records the move.
#[cfg (feature = "use_gtk")]
pub const EMACS_CLASS: &core::ffi::CStr = c"Emacs";
/// termhooks.h 373-412's `enum event_kind kind : 16` shares `include/termhooks.rs`'s
/// `input_event::bits` with `part : 16` (PORTING.md 1.3/P-80).  C 1488/1528 write `inev.kind = x;`
/// and `event.kind = x;`, so the port keeps C's field name in a per-unit macro - the
/// `src/androidterm.rs` 201-207 shape, body-identical.
#[cfg (feature = "use_gtk")]
macro_rules! input_event_bits {
  (kind, $e:expr) => { ((*$e).bits & INPUT_EVENT_KIND_MASK) as event_kind };
  (kind, $e:expr, $v:expr) => {
    (*$e).bits = ((*$e).bits & !INPUT_EVENT_KIND_MASK) | ((($v) as u32) & INPUT_EVENT_KIND_MASK); };
  (part, $e:expr) => { ((*$e).bits >> INPUT_EVENT_PART_SHIFT) as c_int };
  (part, $e:expr, $v:expr) => {
    (*$e).bits = ((*$e).bits & INPUT_EVENT_KIND_MASK)
                 | (((($v) as u32) & INPUT_EVENT_KIND_MASK) << INPUT_EVENT_PART_SHIFT); };
}
/* ==============================================================================================
   C 1297-2281: the second slice.  It opens with the dead `#if 0` block's text (recorded as a
   comment, P-86 ①) and runs through `xg_set_frame_icon`'s `#endif` - the next live definition is
   `get_dialog_title` (C 2288), which the dialog section (C 2282's banner) opens.
   ============================================================================================== */

/* C 1298-1300: C's comment above the dead block:
   "Handle height/width changes (i.e. add/remove/move menu/toolbar).
    The policy is to keep the number of editable lines."  */

/* C 1301-1311: `#if 0` / `static void xg_height_or_width_changed (struct frame *f)` / its body /
   `#endif` - dead text C itself excludes (both of C's arms are this text and the empty `#else`).
   Recorded as a comment; every line is C's own.  */
/*
#if 0
static void
xg_height_or_width_changed (struct frame *f)
{
  gtk_window_resize (GTK_WINDOW (FRAME_GTK_OUTER_WIDGET (f)),
                     FRAME_TOTAL_PIXEL_WIDTH (f),
                     FRAME_TOTAL_PIXEL_HEIGHT (f));
  f->output_data.xp->hint_flags = 0;
  x_wm_set_size_hint (f, 0, 0);
}
#endif
*/

/** Move and resize the outer window of frame F.  WIDTH and HEIGHT are
    the new native pixel sizes of F.  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_frame_set_size_and_position (f: *mut frame, mut width: c_int,
							 mut height: c_int)
{                                                        // C 1316-1391
  let mut outer_height: c_int
    = height + FRAME_TOOLBAR_HEIGHT! (f) + FRAME_MENUBAR_HEIGHT! (f);
  let mut outer_width: c_int = width + FRAME_TOOLBAR_WIDTH! (f);
  let scale: c_int = xg_get_scale (f);
  let mut x: c_int = (*f).left_pos;
  let mut y: c_int = (*f).top_pos;
  let mut gwin: *mut GdkWindow = std::ptr::null_mut ();
  let mut flags: c_int = 0;

  if ! FRAME_GTK_OUTER_WIDGET! (f).is_null ()
    { gwin = gtk_widget_get_window (FRAME_GTK_OUTER_WIDGET! (f)); }
  else
    { gwin = gtk_widget_get_window (FRAME_GTK_WIDGET! (f)); }

  outer_height /= scale;
  outer_width /= scale;
  height = height / scale * scale;
  width = width / scale * scale;

  x /= scale;
  y /= scale;

  /* Full force ahead.  For top-level frames the gravity will get reset
     to NorthWestGravity anyway.  */
  flags |= USSize as c_int;
  if (*f).win_gravity == 3 || (*f).win_gravity == 9
    { flags |= XNegative; }
  if (*f).win_gravity == 6 || (*f).win_gravity == 9
    { flags |= YNegative; }
  flags |= USPosition as c_int;

  xg_wm_set_size_hint (f, flags as c_long, true);

  #[cfg (not (feature = "have_pgtk"))]
  {
    gdk_window_move_resize (gwin, x, y, outer_width, outer_height);
    if ! FRAME_PARENT_FRAME (f).is_null ()
      {
	/* Resize all inner widgets and Cairo surface right away so the
	   next redisplay drawing isn't clipped to the old size.  */
	let mut alloc: GtkAllocation = GtkAllocation { x: 0, y: 0, width: outer_width,
						       height: outer_height };
	gtk_widget_size_allocate (FRAME_GTK_OUTER_WIDGET! (f), &raw mut alloc);
	#[cfg (feature = "use_cairo")]
	{ x_cr_update_surface_desired_size (f, width, height); }
      }
  }
  #[cfg (feature = "have_pgtk")]
  {
    if ! FRAME_GTK_OUTER_WIDGET! (f).is_null ()
      { gdk_window_move_resize (gwin, x, y, outer_width, outer_height); }
    else				/* PGTK child frame.  */
      { gtk_widget_set_size_request (FRAME_GTK_WIDGET! (f),
				     outer_width, outer_height); }
  }

  SET_FRAME_GARBAGED! (f);
  cancel_mouse_face (f);

  /* For child frames, don't wait for events — that would flush the X
     buffer and might show outdated contents in the frame.  Same for
     invisible frames: this way is faster and x_make_frame_visible will
     wait for event anyway.  */
  if FRAME_VISIBLE_P (f) && FRAME_PARENT_FRAME (f).is_null ()
    {
      /* Must call this to flush out events */
      gtk_events_pending ();
      gdk_flush ();
      #[cfg (not (feature = "have_pgtk"))]
      { x_wait_for_event (f, ConfigureNotify); }
    }
  else
    {
      adjust_frame_size (f, FRAME_PIXEL_TO_TEXT_WIDTH (f, width),
			 FRAME_PIXEL_TO_TEXT_HEIGHT (f, height),
			 5, false, Qxg_frame_set_char_size ());
    }
}

#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
/* Convert an X Window WSESC on display DPY to its corresponding GtkWidget.
   Must be done like this, because GtkWidget:s can have "hidden"
   X Window that aren't accessible.

   Return 0 if no widget match WDESC.  */
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_win_to_widget (dpy: *mut Display, wdesc: Window) -> *mut GtkWidget
{                                                        // C 1401-1420
  let mut gdkwin: gpointer;
  let mut gwdesc: *mut GtkWidget = std::ptr::null_mut ();

  block_input ();

  gdkwin = gdk_x11_window_lookup_for_display (gdk_x11_lookup_xdisplay (dpy), wdesc);
  if ! gdkwin.is_null ()
    {
      let mut event: GdkEvent = GdkEvent { any: GdkEventAny {
	  r#type: GDK_NOTHING, window: std::ptr::null_mut (), send_event: 0 } };
      event.any.window = gdkwin as *mut GdkWindow;
      event.any.r#type = GDK_NOTHING;
      gwdesc = gtk_get_event_widget (&raw mut event);
    }

  unblock_input ();
  return gwdesc;
}

/* Set the background of widget W to PIXEL.  */

#[cfg (feature = "use_gtk")]
unsafe fn xg_set_widget_bg (f: *mut frame, w: *mut GtkWidget, pixel: c_ulong)   // C 1426-1458
{
  #[cfg (feature = "have_gtk3")]
  {
    let mut xbg: Emacs_Color = Emacs_Color { pixel: 0, red: 0, green: 0, blue: 0 };
    xbg.pixel = pixel;
    /* C 1431/1433: the two arms of `#ifndef HAVE_PGTK` fill `xbg` differently but share C 1441-
       1451's block.  C's X arm makes the block the body of `if (XQueryColor (...))`; the pgtk
       arm runs its six assignments and then the block unconditionally.  The port puts the arm's
       truth value in one `cond` and keeps the block once (the `xg_set_geometry` `take_body`
       shape, `## Deviations`).  */
    #[cfg (not (feature = "have_pgtk"))]
    let cond: bool = XQueryColor (FRAME_X_DISPLAY! (f), FRAME_X_COLORMAP! (f),
				  &raw mut xbg) != 0;
    #[cfg (feature = "have_pgtk")]
    let cond: bool = {
      xbg.red = ((pixel >> 16) & 0xff) as c_ushort;
      xbg.green = ((pixel >> 8) & 0xff) as c_ushort;
      xbg.blue = ((pixel >> 0) & 0xff) as c_ushort;
      xbg.red |= xbg.red << 8;
      xbg.green |= xbg.green << 8;
      xbg.blue |= xbg.blue << 8;
      true
    };
    if cond
      {
	/* C 1442-1443: `static char const format[] = "* { background-color: #%02x%02x%02x; }";` /
	   `char buffer[sizeof format + 3 * INT_STRLEN_BOUND (xbg.red)];` - `format` keeps C's name
	   and `sizeof format` is the array's size including the NUL, which a const byte-string's
	   length gives (`xg_set_geometry`'s 1113 shape).  */
	const format: &[u8] = b"* { background-color: #%02x%02x%02x; }";
	let mut buffer: [c_char; format.len () + 1 + 3 * INT_STRLEN_BOUND! (c_ushort)]
	  = [0; format.len () + 1 + 3 * INT_STRLEN_BOUND! (c_ushort)];
	sprintf (buffer.as_mut_ptr (), format.as_ptr () as *const c_char,
		 (xbg.red >> 8) as c_int, (xbg.green >> 8) as c_int, (xbg.blue >> 8) as c_int);
	let mut provider: *mut GtkCssProvider = gtk_css_provider_new ();
	gtk_css_provider_load_from_data (provider, buffer.as_ptr (), -1, std::ptr::null_mut ());
	gtk_style_context_add_provider (gtk_widget_get_style_context (w),
					GTK_STYLE_PROVIDER! (provider),
					GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
	g_clear_object! (&raw mut provider);
      }
  }
  #[cfg (not (feature = "have_gtk3"))]
  {
    let mut bg: GdkColor = GdkColor { pixel: 0, red: 0, green: 0, blue: 0 };
    let map: *mut GdkColormap = gtk_widget_get_colormap (w);
    gdk_colormap_query_color (map, pixel, &raw mut bg);
    gtk_widget_modify_bg (FRAME_GTK_WIDGET! (f), GTK_STATE_NORMAL, &raw mut bg);
  }
}

/* Apply dark mode preference to GTK window decorations.  */

#[cfg (all (feature = "use_gtk", feature = "have_pgtk", feature = "have_gsettings"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_set_gtk_theme_dark_mode (dark_mode_p: bool,
						     settings: *mut GtkSettings)
{                                                        // C 1464-1468
  g_object_set (settings, c"gtk-application-prefer-dark-theme".as_ptr (),
		(if dark_mode_p { TRUE } else { FALSE }) as c_int, std::ptr::null_mut ());
}

/* Update all frames' dark mode based on system setting.  */

#[cfg (all (feature = "use_gtk", feature = "have_pgtk", feature = "have_gsettings"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_update_dark_mode_for_all_displays (dark_mode_p: bool)
{                                                        // C 1473-1492
   let mut dpyinfo: *mut pgtk_display_info;
   dpyinfo = x_display_list;
   while ! dpyinfo.is_null ()
     {
       let screen: *mut GdkScreen
	 = gdk_display_get_default_screen ((*dpyinfo).gdpy);
       let settings: *mut GtkSettings
	 = gtk_settings_get_for_screen (screen);
       xg_set_gtk_theme_dark_mode (dark_mode_p, settings);
       dpyinfo = (*dpyinfo).next;
     }

   {
     let mut inev: input_event = std::mem::zeroed ();
     EVENT_INIT (&raw mut inev);
     input_event_bits! (kind, &raw mut inev, TOOLKIT_THEME_CHANGED_EVENT);
     inev.arg = if dark_mode_p { Qdark () } else { Qlight () };
     kbd_buffer_store_event (&raw mut inev as *mut c_void);
   }
}

/* Set initial dark mode for a new frame (called during frame
 * creation).  */

#[cfg (all (feature = "use_gtk", feature = "have_pgtk", feature = "have_gsettings"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_set_initial_dark_mode (f: *mut frame)   // C 1498-1502
{
  let dark_mode_p: bool = xg_get_system_dark_mode ();
  xg_update_dark_mode_for_all_displays (dark_mode_p);
}

/* Callback called when the gtk theme changes.
   We notify lisp code so it can fix faces used for region for example.  */

#[cfg (feature = "use_gtk")]
unsafe extern "C" fn style_changed_cb (go: *mut GObject, spec: *mut GParamSpec,
				       user_data: gpointer)   // C 1509-1559
{
  let mut event: input_event = std::mem::zeroed ();
  let gdpy: *mut GdkDisplay = user_data as *mut GdkDisplay;
  let mut display_name: *const c_char = gdk_display_get_name (gdpy);
  #[cfg (not (feature = "have_pgtk"))]
  let dpy: *mut Display = GDK_DISPLAY_XDISPLAY! (gdpy);
  #[cfg (feature = "have_pgtk")]
  let dpy: *mut GdkDisplay = gdpy;

  #[cfg (not (feature = "have_pgtk"))]
  { if display_name.is_null () { display_name = c"".as_ptr (); } }

  EVENT_INIT (&raw mut event);
  input_event_bits! (kind, &raw mut event, CONFIG_CHANGED_EVENT);
  event.frame_or_window = build_string (display_name);
  event.arg = Qtheme_name ();
  kbd_buffer_store_event (&raw mut event as *mut c_void);

  update_theme_scrollbar_width ();
  update_theme_scrollbar_height ();

  /* If scroll bar width changed, we need set the new size on all frames
     on this display.  */
  if ! dpy.is_null ()
    {
      let mut rest: Lisp_Object;
      let mut frame: Lisp_Object;
      FOR_EACH_FRAME! (rest, frame, {
	  let f: *mut frame = XFRAME (frame);
	  /* C 1546/1548: `#ifndef HAVE_PGTK` tests `FRAME_X_P (f)`, the `#else` `FRAME_PGTK_P
	     (f)`; the arm's predicate is one `let` so C's `if` stays one statement.  */
	  #[cfg (not (feature = "have_pgtk"))]
	  let frame_p: bool = FRAME_X_P (f);
	  #[cfg (feature = "have_pgtk")]
	  let frame_p: bool = FRAME_PGTK_P (f);
	  if FRAME_LIVE_P (f)
	      && frame_p
	      && FRAME_X_DISPLAY! (f) == dpy
	    {
	      ((*FRAME_TERMINAL! (f)).set_scroll_bar_default_width_hook.unwrap_unchecked ())
		(f as *mut c_void);
	      ((*FRAME_TERMINAL! (f)).set_scroll_bar_default_height_hook.unwrap_unchecked ())
		(f as *mut c_void);
	      xg_frame_set_char_size (f, FRAME_PIXEL_WIDTH (f),
				      FRAME_PIXEL_HEIGHT (f));
	    }
	});
    }
}

/* Called when a delete-event occurs on WIDGET.  */

#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" fn delete_cb (widget: *mut GtkWidget, event: *mut GdkEvent,
				user_data: gpointer) -> gboolean   // C 1564-1570
{
  return TRUE;
}
/* Create and set up the GTK widgets for frame F.
   Return true if creation succeeded.  */

#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_create_frame_widgets (f: *mut frame) -> bool   // C 1577-1831
{
  let mut wtop: *mut GtkWidget = std::ptr::null_mut ();
  let mut wvbox: *mut GtkWidget = std::ptr::null_mut ();
  let mut whbox: *mut GtkWidget = std::ptr::null_mut ();
  let mut wfixed: *mut GtkWidget = std::ptr::null_mut ();
  #[cfg (not (feature = "have_gtk3"))]
  let mut style: *mut GtkRcStyle = std::ptr::null_mut ();
  #[cfg (not (feature = "have_pgtk"))]
  let mut imc: *mut GtkIMContext = std::ptr::null_mut ();
  let mut r#type: GtkWindowType = GTK_WINDOW_TOPLEVEL;
  let mut title: *mut c_char = std::ptr::null_mut ();

  block_input ();

  #[cfg (not (feature = "have_pgtk"))]  /* gtk_plug not found. */
  {
    if FRAME_X_EMBEDDED_P! (f)
      {
	let gdpy: *mut GdkDisplay = gdk_x11_lookup_xdisplay (FRAME_X_DISPLAY! (f));
	wtop = gtk_plug_new_for_display (gdpy,
					 (*((*f).output_data.x as *mut xp_output)).parent_desc);
      }
    else
      { wtop = gtk_window_new (r#type); }
  }
  #[cfg (feature = "have_pgtk")]
  {
    if (*f).tooltip
      { r#type = GTK_WINDOW_POPUP; }
    wtop = gtk_window_new (r#type);
    gtk_widget_add_events (wtop, GDK_ALL_EVENTS_MASK);
  }

  gtk_widget_set_app_paintable (wtop, ((*f).alpha_background != 1.0) as gboolean);
  #[cfg (feature = "gtk_check_version_ge_3_10")]
  {
    g_signal_connect! (G_OBJECT! (wtop), c"style-updated".as_ptr (), xg_widget_style_updated,
		       f as gpointer);
  }

  /* gtk_window_set_has_resize_grip is a Gtk+ 3.0 function but Ubuntu
     has backported it to Gtk+ 2.0 and they add the resize grip for
     Gtk+ 2.0 applications also.  But it has a bug that makes Emacs loop
     forever, so disable the grip.  */
  #[cfg (all (not (feature = "have_gtk3"), feature = "have_gtk_window_set_has_resize_grip"))]
  { gtk_window_set_has_resize_grip (GTK_WINDOW! (wtop), FALSE); }

  xg_set_screen (wtop, f);

  wvbox = gtk_box_new! (GTK_ORIENTATION_VERTICAL, 0);
  whbox = gtk_box_new! (GTK_ORIENTATION_HORIZONTAL, 0);
  gtk_box_set_homogeneous (GTK_BOX! (wvbox), FALSE);
  gtk_box_set_homogeneous (GTK_BOX! (whbox), FALSE);

  #[cfg (feature = "have_gtk3")]
  { wfixed = emacs_fixed_new (f as *mut c_void) as *mut GtkWidget; }
  #[cfg (not (feature = "have_gtk3"))]
  { wfixed = gtk_fixed_new (); }

  if wtop.is_null () || wvbox.is_null () || whbox.is_null () || wfixed.is_null ()
    {
      if ! wtop.is_null () { gtk_widget_destroy (wtop); }
      if ! wvbox.is_null () { gtk_widget_destroy (wvbox); }
      if ! whbox.is_null () { gtk_widget_destroy (whbox); }
      if ! wfixed.is_null () { gtk_widget_destroy (wfixed); }

      unblock_input ();
      return false;
    }

  /* Use same names as the Xt port does.  I.e. Emacs.pane.emacs by default */
  gtk_widget_set_name (wtop, EMACS_CLASS.as_ptr ());
  gtk_widget_set_name (wvbox, c"pane".as_ptr ());
  gtk_widget_set_name (wfixed, SSDATA (Vx_resource_name));

  /* If this frame has a title or name, set it in the title bar.  */
  if ! NILP ((*f).title)
    { title = SSDATA (ENCODE_UTF_8 ((*f).title)); }
  else if ! NILP ((*f).name)
    { title = SSDATA (ENCODE_UTF_8 ((*f).name)); }

  if ! title.is_null ()
    { gtk_window_set_title (GTK_WINDOW! (wtop), title); }

  if FRAME_UNDECORATED (f) != 0
    {
      gtk_window_set_decorated (GTK_WINDOW! (wtop), FALSE);
      store_frame_param (f, Qundecorated (), Qt ());
    }

  FRAME_GTK_OUTER_WIDGET! (f) = wtop;
  FRAME_GTK_WIDGET! (f) = wfixed;
  (*((*f).output_data.x as *mut xp_output)).vbox_widget = wvbox;
  (*((*f).output_data.x as *mut xp_output)).hbox_widget = whbox;

  gtk_widget_set_has_window (wfixed, TRUE);

  gtk_container_add (GTK_CONTAINER! (wtop), wvbox);
  gtk_box_pack_start (GTK_BOX! (wvbox), whbox, TRUE, TRUE, 0);
  gtk_box_pack_start (GTK_BOX! (whbox), wfixed, TRUE, TRUE, 0);

  if FRAME_EXTERNAL_TOOL_BAR (f)
    { update_frame_tool_bar (f); }

  /* We don't want this widget double buffered, because we draw on it
     with regular X drawing primitives, so from a GTK/GDK point of
     view, the widget is totally blank.  When an expose comes, this
     will make the widget blank, and then Emacs redraws it.  This flickers
     a lot, so we turn off double buffering.  */

  #[cfg (not (feature = "have_pgtk"))]
  { gtk_widget_set_double_buffered (wfixed, FALSE); }

  #[cfg (not (feature = "gtk_check_version_ge_3_22"))]
  {
    gtk_window_set_wmclass (GTK_WINDOW! (wtop),
			    SSDATA (Vx_resource_name),
			    SSDATA (Vx_resource_class));
  }

  #[cfg (not (feature = "have_pgtk"))]
  {
    /* Add callback to do nothing on WM_DELETE_WINDOW.  The default in
       GTK is to destroy the widget.  We want Emacs to do that instead.  */
    g_signal_connect! (G_OBJECT! (wtop), c"delete-event".as_ptr (), delete_cb, f as gpointer);
  }

  /* Convert our geometry parameters into a geometry string
     and specify it.
     GTK will itself handle calculating the real position this way.  */
  xg_set_geometry (f);
  (*f).win_gravity
    = gtk_window_get_gravity (GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f)));

  /* C 1714-1730: C's one `gtk_widget_add_events` splits by arm around `GDK_EXPOSURE_MASK`
     (`#ifndef HAVE_PGTK`) and the three scroll/touch masks (`#ifdef HAVE_PGTK`); the port adds
     the arm's terms to one `events` and calls once (the arm-chooser shape).  */
  let mut events: c_int = GDK_POINTER_MOTION_MASK;
  #[cfg (not (feature = "have_pgtk"))]
  { events |= GDK_EXPOSURE_MASK; }
  events |= GDK_BUTTON_PRESS_MASK
    | GDK_BUTTON_RELEASE_MASK
    | GDK_KEY_PRESS_MASK
    | GDK_ENTER_NOTIFY_MASK
    | GDK_LEAVE_NOTIFY_MASK
    | GDK_FOCUS_CHANGE_MASK
    | GDK_STRUCTURE_MASK;
  #[cfg (feature = "have_pgtk")]
  {
    events |= GDK_SCROLL_MASK
      | GDK_SMOOTH_SCROLL_MASK
      | GDK_TOUCH_MASK;
  }
  events |= GDK_VISIBILITY_NOTIFY_MASK;
  gtk_widget_add_events (wfixed, events);

  let screen: *mut GdkScreen = gtk_widget_get_screen (wtop);

  #[cfg (not (feature = "have_pgtk"))]
  let visual: *mut GdkVisual
    = gdk_x11_screen_lookup_visual (screen,
				    XVisualIDFromVisual (FRAME_X_VISUAL! (f)));
  #[cfg (feature = "have_pgtk")]
  let visual: *mut GdkVisual = gdk_screen_get_rgba_visual (screen);

  if visual.is_null ()
    { emacs_abort (); }

  gtk_widget_set_visual (wtop, visual);
  gtk_widget_set_visual (wfixed, visual);

  #[cfg (not (feature = "have_pgtk"))]
  {
    /* Must realize the windows so the X window gets created.  It is used
       by callers of this function.  */
    gtk_widget_realize (wfixed);
    FRAME_X_WINDOW! (f) = GTK_WIDGET_TO_X_WIN! (wfixed);
    initial_set_up_x_back_buffer (f);
  }

  /* Since GTK clears its window by filling with the background color,
     we must keep X and GTK background in sync.  */
  xg_set_widget_bg (f, wfixed, FRAME_BACKGROUND_PIXEL (f));

  #[cfg (not (feature = "have_gtk3"))]
  {
    /* Also, do not let any background pixmap to be set, this looks very
       bad as Emacs overwrites the background pixmap with its own idea
       of background color.  */
    style = gtk_widget_get_modifier_style (wfixed);

    /* Must use g_strdup because gtk_widget_modify_style does g_free.  */
    (*style).bg_pixmap_name[GTK_STATE_NORMAL] = g_strdup (c"<none>".as_ptr ());
    gtk_widget_modify_style (wfixed, style);
    gtk_widget_set_can_focus (wfixed, TRUE);
  }
  #[cfg (feature = "have_gtk3")]
  {
    gtk_widget_set_can_focus (wfixed, TRUE);
    #[cfg (feature = "have_pgtk")]
    { gtk_widget_grab_focus (wfixed); }
    gtk_window_set_resizable (GTK_WINDOW! (wtop), TRUE);
  }

  if FRAME_OVERRIDE_REDIRECT (f) != 0
    {
      let gwin: *mut GdkWindow = gtk_widget_get_window (wtop);

      if ! gwin.is_null ()
	{ gdk_window_set_override_redirect (gwin, TRUE); }
    }

  /* Steal a tool tip window we can move ourselves.  */
  (*((*f).output_data.x as *mut xp_output)).ttip_widget = std::ptr::null_mut ();
  (*((*f).output_data.x as *mut xp_output)).ttip_lbl = std::ptr::null_mut ();
  (*((*f).output_data.x as *mut xp_output)).ttip_window = std::ptr::null_mut ();
  #[cfg (not (feature = "have_pgtk"))]
  {
    gtk_widget_set_tooltip_text (wtop, c"Dummy text".as_ptr ());
    g_signal_connect! (wtop, c"query-tooltip".as_ptr (), qttip_cb, f as gpointer);

    imc = gtk_im_multicontext_new ();
    gtk_im_context_set_use_preedit (imc, TRUE);

    g_signal_connect! (G_OBJECT! (imc), c"commit".as_ptr (), xg_im_context_commit, f as gpointer);
    g_signal_connect! (G_OBJECT! (imc), c"preedit-changed".as_ptr (),
		       xg_im_context_preedit_changed, std::ptr::null_mut ());
    g_signal_connect! (G_OBJECT! (imc), c"preedit-end".as_ptr (),
		       xg_im_context_preedit_end, std::ptr::null_mut ());
    (*(FRAME_X_OUTPUT! (f) as *mut xp_output)).im_context = imc;

    g_signal_connect! (G_OBJECT! (wfixed), c"key-press-event".as_ptr (),
		       xg_widget_key_press_event_cb, std::ptr::null_mut ());
  }

  {
    let gs: *mut GtkSettings = gtk_settings_get_for_screen (screen);
    /* Only connect this signal once per screen.  */
    if g_signal_handler_find (G_OBJECT! (gs) as gpointer,
			      G_SIGNAL_MATCH_FUNC,
			      0, 0, std::ptr::null_mut (),
			      core::mem::transmute::<GCallback, gpointer> (G_CALLBACK! (style_changed_cb)),
			      std::ptr::null_mut ()) == 0
      {
        g_signal_connect! (G_OBJECT! (gs), c"notify::gtk-theme-name".as_ptr (),
			   style_changed_cb, gdk_screen_get_display (screen) as gpointer);
      }
  }

  #[cfg (all (feature = "have_pgtk", feature = "have_gsettings"))]
  { xg_set_initial_dark_mode (f); }

  unblock_input ();

  return true;
}

#[cfg (all (feature = "use_gtk", feature = "have_pgtk"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_create_frame_outer_widgets (f: *mut frame)   // C 1835-1932
{
  let mut wtop: *mut GtkWidget;
  let mut wvbox: *mut GtkWidget;
  let mut whbox: *mut GtkWidget;
  let mut r#type: GtkWindowType = GTK_WINDOW_TOPLEVEL;
  let mut title: *mut c_char = std::ptr::null_mut ();

  block_input ();

  wtop = gtk_window_new (r#type);
  gtk_widget_add_events (wtop, GDK_ALL_EVENTS_MASK);

  xg_set_screen (wtop, f);

  wvbox = gtk_box_new! (GTK_ORIENTATION_VERTICAL, 0);
  whbox = gtk_box_new! (GTK_ORIENTATION_HORIZONTAL, 0);
  gtk_box_set_homogeneous (GTK_BOX! (wvbox), FALSE);
  gtk_box_set_homogeneous (GTK_BOX! (whbox), FALSE);

  /* Use same names as the Xt port does.  I.e. Emacs.pane.emacs by default */
  gtk_widget_set_name (wtop, EMACS_CLASS.as_ptr ());
  gtk_widget_set_name (wvbox, c"pane".as_ptr ());

  /* If this frame has a title or name, set it in the title bar.  */
  if ! NILP ((*f).title)
    { title = SSDATA (ENCODE_UTF_8 ((*f).title)); }
  else if ! NILP ((*f).name)
    { title = SSDATA (ENCODE_UTF_8 ((*f).name)); }

  if ! title.is_null ()
    { gtk_window_set_title (GTK_WINDOW! (wtop), title); }

  if FRAME_UNDECORATED (f) != 0
    {
      gtk_window_set_decorated (GTK_WINDOW! (wtop), FALSE);
      store_frame_param (f, Qundecorated (), Qt ());
    }

  FRAME_GTK_OUTER_WIDGET! (f) = wtop;
  (*((*f).output_data.x as *mut xp_output)).vbox_widget = wvbox;
  (*((*f).output_data.x as *mut xp_output)).hbox_widget = whbox;

  gtk_container_add (GTK_CONTAINER! (wtop), wvbox);
  gtk_box_pack_start (GTK_BOX! (wvbox), whbox, TRUE, TRUE, 0);

  if FRAME_EXTERNAL_TOOL_BAR (f)
    { update_frame_tool_bar (f); }

  #[cfg (not (feature = "gtk_check_version_ge_3_22"))]
  {
    gtk_window_set_wmclass (GTK_WINDOW! (wtop),
			    SSDATA (Vx_resource_name),
			    SSDATA (Vx_resource_class));
  }

  /* Convert our geometry parameters into a geometry string
     and specify it.
     GTK will itself handle calculating the real position this way.  */
  xg_set_geometry (f);
  (*f).win_gravity
    = gtk_window_get_gravity (GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f)));

  gtk_window_set_resizable (GTK_WINDOW! (wtop), TRUE);

  if FRAME_OVERRIDE_REDIRECT (f) != 0
    {
      let gwin: *mut GdkWindow = gtk_widget_get_window (wtop);

      if ! gwin.is_null ()
	{ gdk_window_set_override_redirect (gwin, TRUE); }
    }

  /* Steal a tool tip window we can move ourselves.  */
  (*((*f).output_data.x as *mut xp_output)).ttip_widget = std::ptr::null_mut ();
  (*((*f).output_data.x as *mut xp_output)).ttip_lbl = std::ptr::null_mut ();
  (*((*f).output_data.x as *mut xp_output)).ttip_window = std::ptr::null_mut ();

  {
    let screen: *mut GdkScreen = gtk_widget_get_screen (wtop);
    let gs: *mut GtkSettings = gtk_settings_get_for_screen (screen);
    /* Only connect this signal once per screen.  */
    if g_signal_handler_find (G_OBJECT! (gs) as gpointer,
			      G_SIGNAL_MATCH_FUNC,
			      0, 0, std::ptr::null_mut (),
			      core::mem::transmute::<GCallback, gpointer> (G_CALLBACK! (style_changed_cb)),
			      std::ptr::null_mut ()) == 0
      {
        g_signal_connect! (G_OBJECT! (gs), c"notify::gtk-theme-name".as_ptr (),
			   style_changed_cb, gdk_screen_get_display (screen) as gpointer);
      }
  }

  #[cfg (feature = "have_gsettings")]
  { xg_set_initial_dark_mode (f); }

  unblock_input ();
}

#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_free_frame_widgets (f: *mut frame)   // C 1936-1976
{
  if ! FRAME_GTK_OUTER_WIDGET! (f).is_null ()
    {
      let x: *mut xp_output = (*f).output_data.x as *mut xp_output;
      let tbinfo: *mut xg_frame_tb_info
        = g_object_get_data (G_OBJECT! (FRAME_GTK_OUTER_WIDGET! (f)),
			     TB_INFO_KEY.as_ptr ()) as *mut xg_frame_tb_info;
      if ! tbinfo.is_null ()
        { xfree (tbinfo as *mut c_void); }

      if ! (*x).toolbar_widget.is_null () && ! (*x).toolbar_is_packed
	{
	  gtk_widget_destroy ((*x).toolbar_widget);
	  (*x).toolbar_widget = std::ptr::null_mut ();
	}

      /* x_free_frame_resources should have taken care of it */
      #[cfg (not (feature = "have_pgtk"))]
      {
	#[cfg (feature = "have_xdbe")]
	{ eassert! (! FRAME_X_DOUBLE_BUFFERED_P! (f)); }
	g_object_unref ((*(FRAME_X_OUTPUT! (f) as *mut xp_output)).im_context as gpointer);
      }
      gtk_widget_destroy (FRAME_GTK_OUTER_WIDGET! (f));
      /* C 1961: `FRAME_X_WINDOW (f) = 0;` - a `Window` (`c_ulong`) in the X arm and a
	 `GtkWidget *` in the pgtk one, which the pgtk mirror now types, so the port splits the
	 arm (the arm-chooser shape, `## Deviations`).  */
      #[cfg (not (feature = "have_pgtk"))]
      { FRAME_X_WINDOW! (f) = 0; }
      #[cfg (feature = "have_pgtk")]
      { FRAME_X_WINDOW! (f) = std::ptr::null_mut (); }
      #[cfg (not (feature = "have_pgtk"))]
      { FRAME_X_RAW_DRAWABLE! (f) = 0; }
      FRAME_GTK_OUTER_WIDGET! (f) = std::ptr::null_mut ();
      if ! (*x).ttip_widget.is_null ()
        {
          /* Remove ttip_lbl from ttip_widget's custom slot before
             destroying it, to avoid double-free (Bug#41239).  */
          gtk_tooltip_set_custom ((*x).ttip_widget, std::ptr::null_mut ());
          g_object_unref (G_OBJECT! ((*x).ttip_widget) as gpointer);
        }
      if ! (*x).ttip_lbl.is_null ()
        { gtk_widget_destroy ((*x).ttip_lbl); }
    }
}

/* Set the normal size hints for the window manager, for frame F.
   FLAGS is the flags word to use--or 0 meaning preserve the flags
   that the window now has.
   If USER_POSITION, set the User Position
   flag (this is useful when FLAGS is 0).  */

#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_wm_set_size_hint (f: *mut frame, mut flags: c_long,
					       user_position: bool)   // C 1985-2108
{
  /* Must use GTK routines here, otherwise GTK resets the size hints
     to its own defaults.  */
  let mut size_hints: GdkGeometry = std::mem::zeroed ();  /* C 1989: uninitialized (0.1-13) */
  let mut hint_flags: gint = 0;
  let mut base_width: c_int;
  let mut base_height: c_int;
  let win_gravity: c_int = (*f).win_gravity;
  let mut fs_state: Lisp_Object;
  let mut frame: Lisp_Object;
  let scale: c_int = xg_get_scale (f);

  /* Don't set size hints during initialization; that apparently leads
     to a race condition.  See the thread at
     https://lists.gnu.org/r/emacs-devel/2008-10/msg00033.html  */
  if NILP (Vafter_init_time)
      || FRAME_GTK_OUTER_WIDGET! (f).is_null ()
      || ! FRAME_PARENT_FRAME (f).is_null ()
    { return; }

  XSETFRAME! (frame, f);
  fs_state = Fframe_parameter (frame, Qfullscreen ());
  /* C 2006-2011: the fold's `#ifndef HAVE_PGTK` adds the two `x_wm_supports` tests to the
     maximized/fullscreen test; the port hoists the arm's term (the arm-chooser shape).  */
  let mut suppressed: bool = EQ (fs_state, Qmaximized ()) || EQ (fs_state, Qfullboth ());
  #[cfg (not (feature = "have_pgtk"))]
  {
    suppressed = suppressed
      && (x_wm_supports (f, (*FRAME_DISPLAY_INFO! (f)).Xatom_net_wm_state)
	  || x_wm_supports (f, (*FRAME_DISPLAY_INFO! (f)).Xatom_net_wm_state_fullscreen));
  }
  if suppressed
    {
      /* Don't set hints when maximized or fullscreen.  Apparently KWin and
         Gtk3 don't get along and the frame shrinks (!).
      */
      return;
    }

  if flags != 0
    {
      memset (&raw mut size_hints as *mut c_void, 0, core::mem::size_of::<GdkGeometry> ());
      (*((*f).output_data.x as *mut xp_output)).size_hints = size_hints;
      (*((*f).output_data.x as *mut xp_output)).hint_flags = hint_flags as c_long;
    }
  else
    { flags = (*f).size_hint_flags as c_long; }

  size_hints = (*((*f).output_data.x as *mut xp_output)).size_hints;
  hint_flags = (*((*f).output_data.x as *mut xp_output)).hint_flags as c_int;

  hint_flags |= GDK_HINT_RESIZE_INC | GDK_HINT_MIN_SIZE;
  size_hints.width_inc = if frame_resize_pixelwise { 1 } else { FRAME_COLUMN_WIDTH (f) };
  size_hints.height_inc = if frame_resize_pixelwise { 1 } else { FRAME_LINE_HEIGHT (f) };

  hint_flags |= GDK_HINT_BASE_SIZE;
  /* Use one row/col here so base_height/width does not become zero.
     Gtk+ and/or Unity on Ubuntu 12.04 can't handle it.
     Obviously this makes the row/col value displayed off by 1.  */
  base_width = FRAME_TEXT_COLS_TO_PIXEL_WIDTH (f, 1) + FRAME_TOOLBAR_WIDTH! (f);
  base_height = FRAME_TEXT_LINES_TO_PIXEL_HEIGHT (f, 1)
    + FRAME_MENUBAR_HEIGHT! (f) + FRAME_TOOLBAR_HEIGHT! (f);

  size_hints.base_width = base_width;
  size_hints.base_height = base_height;
  size_hints.min_width  = base_width;
  size_hints.min_height = base_height;

  /* These currently have a one to one mapping with the X values, but I
     don't think we should rely on that.  */
  if ! FRAME_PARENT_FRAME (f).is_null ()
    {
      hint_flags |= GDK_HINT_WIN_GRAVITY;
      size_hints.win_gravity = 0;
      if win_gravity == NorthWestGravity
	{ size_hints.win_gravity = GDK_GRAVITY_NORTH_WEST; }
      else if win_gravity == NorthGravity
	{ size_hints.win_gravity = GDK_GRAVITY_NORTH; }
      else if win_gravity == NorthEastGravity
	{ size_hints.win_gravity = GDK_GRAVITY_NORTH_EAST; }
      else if win_gravity == WestGravity
	{ size_hints.win_gravity = GDK_GRAVITY_WEST; }
      else if win_gravity == CenterGravity
	{ size_hints.win_gravity = GDK_GRAVITY_CENTER; }
      else if win_gravity == EastGravity
	{ size_hints.win_gravity = GDK_GRAVITY_EAST; }
      else if win_gravity == SouthWestGravity
	{ size_hints.win_gravity = GDK_GRAVITY_SOUTH_WEST; }
      else if win_gravity == SouthGravity
	{ size_hints.win_gravity = GDK_GRAVITY_SOUTH; }
      else if win_gravity == SouthEastGravity
	{ size_hints.win_gravity = GDK_GRAVITY_SOUTH_EAST; }
      else if win_gravity == StaticGravity
	{ size_hints.win_gravity = GDK_GRAVITY_STATIC; }
    }
  else
    { size_hints.win_gravity = GDK_GRAVITY_NORTH_WEST; }

  if (flags & PPosition) != 0
    { hint_flags |= GDK_HINT_POS; }
  if (flags & USPosition) != 0
    { hint_flags |= GDK_HINT_USER_POS; }
  if (flags & USSize) != 0
    { hint_flags |= GDK_HINT_USER_SIZE; }

  if user_position
    {
      hint_flags &= ! GDK_HINT_POS;
      hint_flags |= GDK_HINT_USER_POS;
    }

  size_hints.base_width /= scale;
  size_hints.base_height /= scale;
  size_hints.width_inc /= scale;
  size_hints.height_inc /= scale;

  if hint_flags as c_long != (*((*f).output_data.x as *mut xp_output)).hint_flags
      || memcmp (&raw const size_hints as *const c_void,
		 &raw const (*((*f).output_data.x as *mut xp_output)).size_hints as *const c_void,
		 core::mem::size_of::<GdkGeometry> ()) != 0
    {
      block_input ();
      gtk_window_set_geometry_hints (GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f)),
                                     std::ptr::null_mut (), &raw mut size_hints, hint_flags);
      (*((*f).output_data.x as *mut xp_output)).size_hints = size_hints;
      (*((*f).output_data.x as *mut xp_output)).hint_flags = hint_flags as c_long;
      unblock_input ();
    }
}

/* Change background color of a frame.
   Since GTK uses the background color to clear the window, we must
   keep the GTK and X colors in sync.
   F is the frame to change,
   BG is the pixel value to change to.  */

#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_set_background_color (f: *mut frame, bg: c_ulong)   // C 2117-2138
{
  if ! FRAME_GTK_WIDGET! (f).is_null ()
    {
      block_input ();
      xg_set_widget_bg (f, FRAME_GTK_WIDGET! (f), FRAME_BACKGROUND_PIXEL (f));

      #[cfg (feature = "use_toolkit_scroll_bars")]
      {
	let mut bar: Lisp_Object;
	bar = FRAME_SCROLL_BARS (f);
	while ! NILP (bar)
	  {
	    let scrollbar: *mut GtkWidget
	      = xg_get_widget_from_map ((*XSCROLL_BAR! (bar)).x_window, FRAME_X_DISPLAY! (f));
	    let webox: *mut GtkWidget = gtk_widget_get_parent (scrollbar);
	    xg_set_widget_bg (f, webox, FRAME_BACKGROUND_PIXEL (f));
	    bar = (*XSCROLL_BAR! (bar)).next;
	  }
      }
      unblock_input ();
    }
}

/* Change the frame's decoration (title bar + resize borders).  This
   might not work with all window managers.  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_set_undecorated (f: *mut frame, undecorated: Lisp_Object)
{                                                        // C 2143-2156
  #[cfg (feature = "have_pgtk")]
  { if FRAME_GTK_OUTER_WIDGET! (f).is_null () { return; } }
  if ! FRAME_GTK_WIDGET! (f).is_null ()
    {
      block_input ();
      gtk_window_set_decorated (GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f)),
				if NILP (undecorated) { TRUE } else { FALSE });
      unblock_input ();
    }
}


/* Restack F1 below F2, above if ABOVE_FLAG is true.  This might not
   work with all window managers.  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_frame_restack (f1: *mut frame, f2: *mut frame, above_flag: bool)
{                                                        // C 2162-2182
  block_input ();
  if ! FRAME_GTK_OUTER_WIDGET! (f1).is_null () && ! FRAME_GTK_OUTER_WIDGET! (f2).is_null ()
    {
      let gwin1: *mut GdkWindow = gtk_widget_get_window (FRAME_GTK_OUTER_WIDGET! (f1));
      let gwin2: *mut GdkWindow = gtk_widget_get_window (FRAME_GTK_OUTER_WIDGET! (f2));
      let mut frame1: Lisp_Object;
      let mut frame2: Lisp_Object;

      XSETFRAME! (frame1, f1);
      XSETFRAME! (frame2, f2);

      gdk_window_restack (gwin1, gwin2, above_flag as gboolean);
      #[cfg (not (feature = "have_pgtk"))]
      { XSync (FRAME_X_DISPLAY! (f1), False); }
      #[cfg (feature = "have_pgtk")]
      { gdk_flush (); }
    }
  unblock_input ();
}


/* Don't show frame in taskbar, don't ALT-TAB to it.  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_set_skip_taskbar (f: *mut frame, skip_taskbar: Lisp_Object)
{                                                        // C 2187-2202
  block_input ();
  /* C 2190/2196: C's `#ifndef HAVE_PGTK` tests `FRAME_GTK_WIDGET (f)`, the `#else`
     `FRAME_GTK_OUTER_WIDGET (f)`, around one shared body (the arm-chooser shape).  */
  #[cfg (not (feature = "have_pgtk"))]
  let cond: bool = ! FRAME_GTK_WIDGET! (f).is_null ();
  #[cfg (feature = "have_pgtk")]
  let cond: bool = ! FRAME_GTK_OUTER_WIDGET! (f).is_null ();
  if cond
    {
      gdk_window_set_skip_taskbar_hint
	(gtk_widget_get_window (FRAME_GTK_OUTER_WIDGET! (f)),
	 if NILP (skip_taskbar) { FALSE } else { TRUE });
    }
  unblock_input ();
}


/* Don't give frame focus.  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_set_no_focus_on_map (f: *mut frame, no_focus_on_map: Lisp_Object)
{                                                        // C 2207-2222
  #[cfg (feature = "have_pgtk")]
  { if FRAME_GTK_OUTER_WIDGET! (f).is_null () { return; } }
  block_input ();
  if ! FRAME_GTK_WIDGET! (f).is_null ()
    {
      let gwin: *mut GtkWindow = GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f));
      let g_no_focus_on_map: gboolean = if NILP (no_focus_on_map) { TRUE } else { FALSE };

      gtk_window_set_focus_on_map (gwin, g_no_focus_on_map);
    }
  unblock_input ();
}


#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_set_no_accept_focus (f: *mut frame, no_accept_focus: Lisp_Object)
{                                                        // C 2226-2244
  let g_no_accept_focus: gboolean = if NILP (no_accept_focus) { TRUE } else { FALSE };
  #[cfg (feature = "have_pgtk")]
  {
    if FRAME_GTK_OUTER_WIDGET! (f).is_null ()
      {
	if ! FRAME_WIDGET! (f).is_null ()
	  { gtk_widget_set_can_focus (FRAME_WIDGET! (f), g_no_accept_focus); }
	return;
      }
  }
  block_input ();
  if ! FRAME_GTK_WIDGET! (f).is_null ()
    {
      let gwin: *mut GtkWindow = GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f));
      gtk_window_set_accept_focus (gwin, g_no_accept_focus);
    }
  unblock_input ();
}

#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_set_override_redirect (f: *mut frame,
						   override_redirect: Lisp_Object)
{                                                        // C 2247-2259
  block_input ();

  if ! FRAME_GTK_OUTER_WIDGET! (f).is_null ()
    {
      let gwin: *mut GdkWindow = gtk_widget_get_window (FRAME_GTK_OUTER_WIDGET! (f));

      gdk_window_set_override_redirect (gwin, if NILP (override_redirect) { FALSE } else { TRUE });
    }

  unblock_input ();
}

#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
/* Set the frame icon to ICON_PIXMAP/MASK.  This must be done with GTK
   functions so GTK does not overwrite the icon.  */

#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_set_frame_icon (f: *mut frame, icon_pixmap: Pixmap,
					    icon_mask: Pixmap)   // C 2266-2277
{
  #[cfg (feature = "have_pgtk")]
  { if FRAME_GTK_OUTER_WIDGET! (f).is_null () { return; } }
  let gp: *mut GdkPixbuf = xg_get_pixbuf_from_pix_and_mask (f, icon_pixmap, icon_mask);
  if ! gp.is_null ()
    { gtk_window_set_icon (GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f)), gp); }
}

/* C 2282-2284's "Dialog functions" banner, carried as C's own text at its position.  */
/* C: /***********************************************************************
   C:                       Dialog functions
   C:  ***********************************************************************/  */

/* C 2285-2286's comment above `get_dialog_title`, carried as C's own text.  */
/* C: /* Return the dialog title to use for a dialog of type KEY.
   C:    This is the encoding used by lwlib.  We use the same for GTK.  */  */

/// C 2288-2316: `static const char *get_dialog_title (char key)` - C's `switch` over the ten
/// letters becomes a `match` whose fall-through pairs are `|` alternatives (PORTING.md 2.2), so
/// the `switch`/`case`/`break` tokens have no Rust counterpart
/// (`docs/ports/macro-body-notes.tsv`'s row); C's `title` initialiser, the five literals and the
/// final `return` are unchanged.
/// C: static const char *
/// C: get_dialog_title (char key)
#[cfg (feature = "use_gtk")]
unsafe fn get_dialog_title (key: c_char) -> *const c_char
{
  let mut title: *const c_char = c"".as_ptr ();                        // C 2291

  match key as u8
    {
    b'E' | b'e' =>                                                    // C 2294
      { title = c"Error".as_ptr (); }                                 // C 2295

    b'I' | b'i' =>                                                    // C 2298
      { title = c"Information".as_ptr (); }                           // C 2299

    b'L' | b'l' =>                                                    // C 2302
      { title = c"Prompt".as_ptr (); }                                // C 2303

    b'P' | b'p' =>                                                    // C 2306
      { title = c"Prompt".as_ptr (); }                                // C 2307

    b'Q' | b'q' =>                                                    // C 2310
      { title = c"Question".as_ptr (); }                              // C 2311

    _ => {}
    }

  title                                                               // C 2315
}

/* C 2318-2327's comment above `dialog_delete_callback`, carried as C's own text.  */
/* C: /* Callback for dialogs that get WM_DELETE_WINDOW.  We pop down
   C:    the dialog, but return TRUE so the event does not propagate further
   C:    in GTK.  This prevents GTK from destroying the dialog widget automatically
   C:    and we can always destroy the widget manually, regardless of how
   C:    it was popped down (button press or WM_DELETE_WINDOW).
   C:    W is the dialog widget.
   C:    EVENT is the GdkEvent that represents WM_DELETE_WINDOW (not used).
   C:    user_data is NULL (not used).

   C:    Returns TRUE to end propagation of event.  */  */

/// C 2329-2334: `static gboolean dialog_delete_callback (GtkWidget *w, GdkEvent *event,
/// gpointer user_data)` - `static` in C, but C 2398 takes its address for `g_signal_connect`
/// (through `G_CALLBACK`), so the port defines it `unsafe extern "C" fn` (the `delete_cb` shape
/// above).
/// C: static gboolean
/// C: dialog_delete_callback (GtkWidget *w, GdkEvent *event, gpointer user_data)
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn dialog_delete_callback (w: *mut GtkWidget, event: *mut GdkEvent,
					     user_data: gpointer) -> gboolean
{
  gtk_widget_unmap (w);                                                 // C 2332
  TRUE                                                                  // C 2333
}

/* C 2336-2341's comment above `create_dialog`, carried as C's own text.  */
/* C: /* Create a popup dialog window.  See also xg_create_widget below.
   C:    WV is a widget_value describing the dialog.
   C:    SELECT_CB is the callback to use when a button has been pressed.
   C:    DEACTIVATE_CB is the callback to use when the dialog pops down.

   C:    Returns the GTK dialog widget.  */  */

/// C 2343-2457: `static GtkWidget *create_dialog (widget_value *wv, GCallback select_cb,
/// GCallback deactivate_cb)` - C 2363-2372's `#if GTK_CHECK_VERSION (3, 12, 0)` pair is the
/// `gtk_check_version_ge_3_12` feature (the two arms assign the same `cur_box`), and C 2419-2424's
/// `#if GTK_CHECK_VERSION (3, 14, 0)` pair is `gtk_check_version_ge_3_14`.  C 2361's `bool` local,
/// C 2430's `strlen` conversion and C 2445's `++button_nr` are the port's `bool`, `as c_int` and
/// two statements.
/// C: static GtkWidget *
/// C: create_dialog (widget_value *wv,
/// C:                GCallback select_cb,
/// C:                GCallback deactivate_cb)
#[cfg (feature = "use_gtk")]
unsafe fn create_dialog (wv: *mut widget_value, select_cb: GCallback,
			 deactivate_cb: GCallback) -> *mut GtkWidget
{
  let title: *const c_char = get_dialog_title (*(*wv).name as c_char);  // C 2348
  let mut total_buttons: c_int = *(*wv).name.offset (1) as c_int - b'0' as c_int;   // C 2349
  let mut right_buttons: c_int = *(*wv).name.offset (4) as c_int - b'0' as c_int;   // C 2350
  let left_buttons: c_int;                                             // C 2351
  let mut button_nr: c_int = 0;                                        // C 2352
  let mut button_spacing: c_int = 10;                                  // C 2353
  let wdialog: *mut GtkWidget = gtk_dialog_new ();                     // C 2354
  let wd: *mut GtkDialog = GTK_DIALOG! (wdialog);                      // C 2355
  let mut item: *mut widget_value;                                     // C 2356
  /* C leaves `whbox_down` uninitialised in its `else` arm (PORTING.md 1.5); C 2448 reads it only
     under `make_two_rows`, which is exactly the arm that stores it.  */
  let mut whbox_down: *mut GtkWidget = std::ptr::null_mut ();          // C 2357

  /* C 2359-2360's note, carried as C's own text at its position.  */
  /* C: /* If the number of buttons is greater than 4, make two rows of buttons
     C:    instead.  This looks better.  */  */
  let make_two_rows: bool = total_buttons > 4;                         // C 2361

  /* C 2363's `#if GTK_CHECK_VERSION (3, 12, 0)` - the `gtk_check_version_ge_3_12` feature.  */
  let mut cur_box: *mut GtkBox;                                        // C 2368/2371
  #[cfg (feature = "gtk_check_version_ge_3_12")]
  {
    let gbld: *mut GtkBuilder = gtk_builder_new ();                    // C 2364
    let go: *mut GObject
      = gtk_buildable_get_internal_child (GTK_BUILDABLE! (wd), gbld,
					  c"action_area".as_ptr ());       // C 2365-2367
    cur_box = GTK_BOX! (go);                                           // C 2368
    g_object_unref (G_OBJECT! (gbld));                                  // C 2369
  }
  #[cfg (not (feature = "gtk_check_version_ge_3_12"))]
  { cur_box = GTK_BOX! (gtk_dialog_get_action_area (wd)); }             // C 2371

  if right_buttons == 0 { right_buttons = total_buttons / 2; }          // C 2374
  left_buttons = total_buttons - right_buttons;                         // C 2375

  gtk_window_set_title (GTK_WINDOW! (wdialog), title);                  // C 2377
  gtk_widget_set_name (wdialog, c"emacs-dialog".as_ptr ());             // C 2378


  if make_two_rows                                                      // C 2381
    {
      let wvbox: *mut GtkWidget = gtk_box_new! (GTK_ORIENTATION_VERTICAL, button_spacing);   // C 2383
      let whbox_up: *mut GtkWidget = gtk_box_new! (GTK_ORIENTATION_HORIZONTAL, 0);   // C 2384
      gtk_box_set_homogeneous (GTK_BOX! (wvbox), TRUE);                 // C 2385
      gtk_box_set_homogeneous (GTK_BOX! (whbox_up), FALSE);             // C 2386
      whbox_down = gtk_box_new! (GTK_ORIENTATION_HORIZONTAL, 0);        // C 2387
      gtk_box_set_homogeneous (GTK_BOX! (whbox_down), FALSE);           // C 2388

      gtk_box_pack_start (cur_box, wvbox, FALSE, FALSE, 0);             // C 2390
      gtk_box_pack_start (GTK_BOX! (wvbox), whbox_up, FALSE, FALSE, 0); // C 2391
      gtk_box_pack_start (GTK_BOX! (wvbox), whbox_down, FALSE, FALSE, 0);   // C 2392

      cur_box = GTK_BOX! (whbox_up);                                    // C 2394
    }

  g_signal_connect! (G_OBJECT! (wdialog), c"delete-event".as_ptr (),    // C 2397
		    dialog_delete_callback, std::ptr::null_mut ());     // C 2398

  if deactivate_cb.is_some ()                                           // C 2400
    {
      /* C 2402/2403 pass the *variable* `deactivate_cb`, which the port's `g_signal_connect!`
	 macro would wrap a second time in `G_CALLBACK!` - and that macro needs a function item,
	 not a `GCallback` value (measured: `E0605`, this slice's first arm run).  The two calls
	 therefore stand in the macro's own expansion, handler and all.  */
      g_signal_connect_data (G_OBJECT! (wdialog) as gpointer, c"close".as_ptr (),
			     deactivate_cb, std::ptr::null_mut (), None,
			     0 as GConnectFlags);                          // C 2402
      g_signal_connect_data (G_OBJECT! (wdialog) as gpointer, c"response".as_ptr (),
			     deactivate_cb, std::ptr::null_mut (), None,
			     0 as GConnectFlags);                          // C 2403
    }

  item = (*wv).contents;                                                // C 2406
  while !item.is_null ()
    {
      let utf8_label: *mut c_char = get_utf8_string ((*item).value);    // C 2408
      let mut w: *mut GtkWidget;                                        // C 2409
      let mut req: GtkRequisition = GtkRequisition { width: 0, height: 0 };   // C 2410

      if !(*item).name.is_null () && strcmp ((*item).name, c"message".as_ptr ()) == 0   // C 2412
	{
	  let wvbox: *mut GtkBox = GTK_BOX! (gtk_dialog_get_content_area (wd));   // C 2414
	  /* This is the text part of the dialog.  */                       // C 2415
	  w = gtk_label_new (utf8_label);                                   // C 2416
	  gtk_box_pack_start (wvbox, gtk_label_new (c"".as_ptr ()), FALSE, FALSE, 0);   // C 2417
	  gtk_box_pack_start (wvbox, w, TRUE, TRUE, 0);                     // C 2418
	  /* C 2419's `#if GTK_CHECK_VERSION (3, 14, 0)` - the `gtk_check_version_ge_3_14` feature.  */
	  #[cfg (feature = "gtk_check_version_ge_3_14")]
	  {
	    gtk_widget_set_halign (w, GTK_ALIGN_START);                     // C 2420
	    gtk_widget_set_valign (w, GTK_ALIGN_CENTER);                    // C 2421
	  }
	  #[cfg (not (feature = "gtk_check_version_ge_3_14"))]
	  { gtk_misc_set_alignment (GTK_MISC! (w), 0.1, 0.5); }             // C 2423
	  /* C 2425-2426's note, carried as C's own text at its position.  */
	  /* C: /* Try to make dialog look better.  Must realize first so
	     C:    the widget can calculate the size it needs.  */  */
	  gtk_widget_realize (w);                                           // C 2427
	  gtk_widget_get_preferred_size (w, std::ptr::null_mut (), &raw mut req);   // C 2428
	  gtk_box_set_spacing (wvbox, req.height);                          // C 2429
	  if !(*item).value.is_null () && strlen ((*item).value) > 0        // C 2430
	    { button_spacing = 2 * req.width / strlen ((*item).value) as c_int; }   // C 2431
	  if button_spacing < 10 { button_spacing = 10; }                    // C 2432
	}
      else
	{
	  /* This is one button to add to the dialog.  */                   // C 2436
	  w = gtk_button_new_with_label (utf8_label);                       // C 2437
	  if !(*item).enabled                                               // C 2438
	    { gtk_widget_set_sensitive (w, FALSE); }                        // C 2439
	  if select_cb.is_some ()                                           // C 2440
	    {
	      /* C 2441-2442's `select_cb` is the variable, so this call takes the macro's own
		 expansion as above.  */
	      g_signal_connect_data (G_OBJECT! (w) as gpointer, c"clicked".as_ptr (),
				     select_cb, (*item).call_data, None,
				     0 as GConnectFlags);                   // C 2441-2442
	    }

	  gtk_box_pack_start (cur_box, w, TRUE, TRUE, button_spacing as guint);   // C 2444
	  button_nr += 1;                                                    // C 2445
	  if button_nr == left_buttons
	    {
	      if make_two_rows
		{ cur_box = GTK_BOX! (whbox_down); }                         // C 2448
	    }
	}

     if !utf8_label.is_null ()                                           // C 2452
       { g_free (utf8_label as *mut c_void); }                           // C 2453
     item = (*item).next;                                                // C 2406 (the loop's step)
    }

  wdialog                                                               // C 2456
}

/* C 2459-2465: `struct xg_dialog_data` - the record the three callbacks below share.  C's `loop`
   member is the Rust keyword, so the port spells it `r#loop` (C's own name; the
   `lib/include/sfnt.rs` 1994 device).  */
#[cfg (feature = "use_gtk")]
#[repr (C)]
pub struct xg_dialog_data
{
  pub r#loop: *mut GMainLoop,             // C 2461
  pub response: c_int,                    // C 2462
  pub w: *mut GtkWidget,                  // C 2463
  pub timerid: guint,                     // C 2464
}

/* C 2467-2469's comment above `xg_dialog_response_cb`, carried as C's own text.  */
/* C: /* Function that is called when the file or font dialogs pop down.
   C:    W is the dialog widget, RESPONSE is the response code.
   C:    USER_DATA is what we passed in to g_signal_connect.  */  */

/// C 2471-2479: `static void xg_dialog_response_cb (GtkDialog *w, gint response,
/// gpointer user_data)` - `static` in C and C 2545 takes its address through `G_CALLBACK`, so
/// the port defines it `unsafe extern "C" fn`; C 2476's `void *` to `struct xg_dialog_data *`
/// conversion is the plain cast.
/// C: static void
/// C: xg_dialog_response_cb (GtkDialog *w, gint response, gpointer user_data)
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn xg_dialog_response_cb (w: *mut GtkDialog, response: gint,
					    user_data: gpointer)
{
  let dd: *mut xg_dialog_data = user_data as *mut xg_dialog_data;       // C 2476
  (*dd).response = response;                                            // C 2477
  g_main_loop_quit ((*dd).r#loop);                                       // C 2478
}


/* C 2482's comment above `pop_down_dialog`, carried as C's own text.  */
/* C: /*  Destroy the dialog.  This makes it pop down.  */  */

/// C 2484-2497: `static void pop_down_dialog (void *arg)` - the unwind function C 2551 registers
/// with `record_unwind_protect_ptr`, so the port defines it `unsafe extern "C" fn` with the
/// mirror's `Option<unsafe extern "C" fn (*mut c_void)>` signature; C 2490/2491's two truth tests
/// are the port's `! … is_null ()` and `!= 0`.
/// C: static void
/// C: pop_down_dialog (void *arg)
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn pop_down_dialog (arg: *mut c_void)
{
  let dd: *mut xg_dialog_data = arg as *mut xg_dialog_data;             // C 2487

  block_input ();                                                       // C 2489
  if !(*dd).w.is_null () { gtk_widget_destroy ((*dd).w); }              // C 2490
  if (*dd).timerid != 0 { g_source_remove ((*dd).timerid); }            // C 2491

  g_main_loop_quit ((*dd).r#loop);                                       // C 2493
  g_main_loop_unref ((*dd).r#loop);                                      // C 2494

  unblock_input ();                                                     // C 2496
}

/* C 2499-2500's comment above `xg_maybe_add_timer`, carried as C's own text.  */
/* C: /* If there are any emacs timers pending, add a timeout to main loop in DATA.
   C:    Pass DATA as gpointer so we can use this as a callback.  */  */

/* Use-site declarations (P-88 (1)): the one name this slice calls and no mirror in the unit's
   include graph carries.  C: keyboard.h 521: `extern struct timespec timer_check (void);` - the
   `src/haikumenu.rs` 116 spelling.  */
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  /// C: keyboard.h 521: `extern struct timespec timer_check (void);` - C 2506's call.
  pub fn timer_check () -> timespec;
}

/// C 2502-2519: `static gboolean xg_maybe_add_timer (gpointer data)` - `static` in C, and its
/// address is C 2516's `g_timeout_add` argument, so an `unsafe extern "C" fn`; C 2513's
/// `TIMESPEC_HZ / 1000` is `lib/include/timespec.rs` 34's constant, C 2514's `int ms` and
/// C 2515's `(guint) -1` are the port's `c_int` and `-1 as guint`.
/// C: static gboolean
/// C: xg_maybe_add_timer (gpointer data)
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn xg_maybe_add_timer (data: gpointer) -> gboolean
{
  let dd: *mut xg_dialog_data = data as *mut xg_dialog_data;            // C 2505
  let next_time: timespec = timer_check ();                             // C 2506

  (*dd).timerid = 0;                                                    // C 2508

  if timespec_valid_p (next_time)                                       // C 2510
    {
      let s: time_t = next_time.tv_sec;                                 // C 2512
      let per_ms: c_int = TIMESPEC_HZ / 1000;                           // C 2513
      let ms: c_int = ((next_time.tv_nsec + per_ms as c_long - 1)
		       / per_ms as c_long) as c_int;                    // C 2514
      /* C 2515's `((guint) -1 - ms) / 1000`: the `(guint) -1` cast is the port's `! 0 as guint`
	 (the `lib/include/w32.c` device for a negative `DWORD`), and the whole expression is
	 converted to `time_t` for the comparison with `s`, exactly as C's arithmetic conversions
	 do (the RHS is a `guint` and `s` is a `time_t`).  */
      if s <= (((! 0 as guint) - ms as guint) / 1000) as c_long         // C 2515
	{
	  (*dd).timerid
	    = g_timeout_add ((s * 1000 + ms as c_long) as guint,
			     Some (xg_maybe_add_timer), dd as gpointer);   // C 2516
	}
    }
  FALSE                                                                 // C 2518
}


/* C 2522-2524's comment above `xg_dialog_run`, carried as C's own text.  */
/* C: /* Pops up a modal dialog W and waits for response.
   C:    We don't use gtk_dialog_run because we want to process emacs timers.
   C:    The dialog W is not destroyed when this function returns.  */  */

/// C 2526-2560: `static int xg_dialog_run (struct frame *f, GtkWidget *w)` - `static` in C with
/// one call site, so a plain `unsafe fn`; C 2529's `SPECPDL_INDEX` and C 2551's
/// `record_unwind_protect_ptr` are `include/lisp.rs` 2624/4094's rows, C 2553's `(void)` cast is
/// the port's bare call, and C 2556/2539's `0`/`GTK_RESPONSE_CANCEL` are the null pointer and the
/// mirror's placeholder constant.
/// C: static int
/// C: xg_dialog_run (struct frame *f, GtkWidget *w)
#[cfg (feature = "use_gtk")]
unsafe fn xg_dialog_run (f: *mut frame, w: *mut GtkWidget) -> c_int
{
  let count: specpdl_ref = SPECPDL_INDEX ();                            // C 2529
  /* C leaves the record uninitialised and fills its four members at C 2538-2541; Rust's
     definite-initialisation analysis rejects field-by-field assignment, so the port zeroes it
     first (PORTING.md 1.5) and then writes the same four members.  */
  let mut dd: xg_dialog_data = core::mem::zeroed ();                    // C 2530

  xg_set_screen (w, f);                                                 // C 2532
  gtk_window_set_transient_for (GTK_WINDOW! (w),                        // C 2533
				GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f)));   // C 2534
  gtk_window_set_destroy_with_parent (GTK_WINDOW! (w), TRUE);           // C 2535
  gtk_window_set_modal (GTK_WINDOW! (w), TRUE);                         // C 2536

  dd.r#loop = g_main_loop_new (std::ptr::null_mut (), FALSE);            // C 2538
  dd.response = GTK_RESPONSE_CANCEL;                                    // C 2539
  dd.w = w;                                                             // C 2540
  dd.timerid = 0;                                                       // C 2541

  g_signal_connect! (G_OBJECT! (w),                                     // C 2543
		     c"response".as_ptr (),                             // C 2544
		     xg_dialog_response_cb,                             // C 2545
		     (&raw mut dd) as gpointer);                         // C 2546
  /* Don't destroy the widget if closed by the window manager close button.  */   // C 2547
  g_signal_connect! (G_OBJECT! (w), c"delete-event".as_ptr (),
		     gtk_true, std::ptr::null_mut ());                  // C 2548
  gtk_widget_show (w);                                                  // C 2549

  record_unwind_protect_ptr (Some (pop_down_dialog), (&raw mut dd) as *mut c_void);   // C 2551

  xg_maybe_add_timer ((&raw mut dd) as gpointer);                       // C 2553 (C's `(void)` cast)
  g_main_loop_run (dd.r#loop);                                          // C 2554

  dd.w = std::ptr::null_mut ();                                         // C 2556
  unbind_to (count, Qnil ());                                           // C 2557

  dd.response                                                           // C 2559
}

/* C 2562's form feed and C 2563-2565's "File dialog functions" banner, carried as C's own text.  */
/* C: /***********************************************************************
   C:                       File dialog functions
   C:  ***********************************************************************/  */

/* C 2566's comment above `xg_uses_old_file_dialog`, carried as C's own text.  */
/* C: /* Return true if the old file selection dialog is being used.  */  */

/// C 2568-2576: `bool xg_uses_old_file_dialog (void)` - non-`static`, so `#[unsafe(no_mangle)]`
/// with the C ABI; C 2571-2575's `#ifdef HAVE_GTK_FILE_SELECTION_NEW` pair is the
/// `have_gtk_file_selection_new` feature (registered by this slice), and C's `x_gtk_…` object is
/// the Lisp `bool` `include/globals.rs` 7193 carries.
/// C: bool
/// C: xg_uses_old_file_dialog (void)
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_uses_old_file_dialog () -> bool
{
  /* C 2571's `#ifdef HAVE_GTK_FILE_SELECTION_NEW`.  */
  #[cfg (feature = "have_gtk_file_selection_new")]
  { return x_gtk_use_old_file_dialog; }                                // C 2572
  #[cfg (not (feature = "have_gtk_file_selection_new"))]
  { return false; }                                                    // C 2574
}


/// C 2579: `typedef char * (*xg_get_file_func) (GtkWidget *);` - the type the three
/// `*func = …` stores below and C 2838's `(*func) (w)` call use.  The mirror's callback shape
/// (`Option<unsafe extern "C" fn …>`, PORTING.md 1.4) is what the port's `xg_get_file_func` is.
#[cfg (feature = "use_gtk")]
pub type xg_get_file_func = Option<unsafe extern "C" fn (w: *mut GtkWidget) -> *mut c_char>;

/* C 2581-2582's comment above `xg_get_file_name_from_chooser`, carried as C's own text.  */
/* C: /* Return the selected file for file chooser dialog W.
   C:    The returned string must be free:d.  */  */

/// C 2584-2588: `static char *xg_get_file_name_from_chooser (GtkWidget *w)` - `static` in C, and
/// C 2735 stores its address in the caller's `func`, so `unsafe extern "C" fn`.
/// C: static char *
/// C: xg_get_file_name_from_chooser (GtkWidget *w)
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn xg_get_file_name_from_chooser (w: *mut GtkWidget) -> *mut c_char
{
  gtk_file_chooser_get_filename (GTK_FILE_CHOOSER! (w))                // C 2587
}

/* C 2590-2591's comment above `xg_toggle_visibility_cb`, carried as C's own text.  */
/* C: /* Callback called when the "Show hidden files" toggle is pressed.
   C:    WIDGET is the toggle widget, DATA is the file chooser dialog.  */  */

/// C 2593-2600: `static void xg_toggle_visibility_cb (GtkWidget *widget, gpointer data)` - a
/// callback C 2681's `g_signal_connect` takes the address of (through `G_CALLBACK`), so
/// `unsafe extern "C" fn`; C's `&visible` is the port's `&raw mut visible` and C 2599's `!visible`
/// is the port's `(visible == 0) as gboolean` (C's `!` on an int is 0/1).
/// C: static void
/// C: xg_toggle_visibility_cb (GtkWidget *widget, gpointer data)
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn xg_toggle_visibility_cb (widget: *mut GtkWidget, data: gpointer)
{
  let dialog: *mut GtkFileChooser = GTK_FILE_CHOOSER! (data);          // C 2596
  let mut visible: gboolean = 0;                                       // C 2597
  g_object_get (G_OBJECT! (dialog) as gpointer, c"show-hidden".as_ptr (),
		&raw mut visible, std::ptr::null_mut::<c_void> ());    // C 2598
  g_object_set (G_OBJECT! (dialog) as gpointer, c"show-hidden".as_ptr (),
		(visible == 0) as gboolean,
		std::ptr::null_mut::<c_void> ());                      // C 2599
}


/* C 2603-2607's comment above `xg_toggle_notify_cb`, carried as C's own text.  */
/* C: /* Callback called when a property changes in a file chooser.
   C:    GOBJECT is the file chooser dialog, ARG1 describes the property.
   C:    USER_DATA is the toggle widget in the file chooser dialog.
   C:    We use this to update the "Show hidden files" toggle when the user
   C:    changes that property by right clicking in the file list.  */  */

/// C 2609-2629: `static void xg_toggle_notify_cb (GObject *gobject, GParamSpec *arg1,
/// gpointer user_data)` - C 2683 takes its address, so `unsafe extern "C" fn`; C 2620's
/// `!!visible != !!toggle_on` is the port's two `!= 0` tests, and C 2622's `(gpointer) G_CALLBACK
/// (…)` cast is the `GCallback`-to-`gpointer` transmute this file already uses (C 2344's device).
/// C: static void
/// C: xg_toggle_notify_cb (GObject *gobject, GParamSpec *arg1, gpointer user_data)
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn xg_toggle_notify_cb (gobject: *mut GObject, arg1: *mut GParamSpec,
					 user_data: gpointer)
{
  if strcmp ((*arg1).name, c"show-hidden".as_ptr ()) == 0             // C 2612
    {
      let wtoggle: *mut GtkWidget = GTK_WIDGET! (user_data);           // C 2614
      let mut visible: gboolean = 0;                                   // C 2615
      let mut toggle_on: gboolean = 0;

      g_object_get (G_OBJECT! (gobject) as gpointer, c"show-hidden".as_ptr (),
		    &raw mut visible, std::ptr::null_mut::<c_void> ());   // C 2617
      toggle_on = gtk_toggle_button_get_active (GTK_TOGGLE_BUTTON! (wtoggle));   // C 2618

      if (visible != 0) != (toggle_on != 0)                            // C 2620
	{
	  let cb: gpointer
	    = core::mem::transmute::<GCallback, gpointer> (
		G_CALLBACK! (xg_toggle_visibility_cb));                // C 2622
	  /* C 2623/2625 pass C's `gpointer cb` where the prototype takes a `GCallback`; the port
	     transmutes the stored pointer back (C's own implicit conversion).  */
	  g_signal_handlers_block_by_func (G_OBJECT! (wtoggle) as gpointer,
					   core::mem::transmute::<gpointer, GCallback> (cb),
					   gobject as gpointer);        // C 2623
	  gtk_toggle_button_set_active (GTK_TOGGLE_BUTTON! (wtoggle), visible);   // C 2624
	  g_signal_handlers_unblock_by_func (G_OBJECT! (wtoggle) as gpointer,
					     core::mem::transmute::<gpointer, GCallback> (cb),
					     gobject as gpointer);      // C 2625
	}
      x_gtk_show_hidden_files = visible != 0;                          // C 2627
    }
}

/* C 2631-2640's comment above `xg_get_file_with_chooser`, carried as C's own text.  */
/* C: /* Read a file name from the user using a file chooser dialog.
   C:    F is the current frame.
   C:    PROMPT is a prompt to show to the user.  May not be NULL.
   C:    DEFAULT_FILENAME is a default selection to be displayed.  May be NULL.
   C:    If MUSTMATCH_P, the returned file name must be an existing
   C:    file.  (Actually, this only has cosmetic effects, the user can
   C:    still enter a non-existing file.)  *FUNC is set to a function that
   C:    can be used to retrieve the selected file name from the returned widget.

   C:    Returns the created widget.  */  */

/// C 2642-2737: `static GtkWidget *xg_get_file_with_chooser (struct frame *f, char *prompt,
/// char *default_filename, bool mustmatch_p, bool only_dir_p, xg_get_file_func *func)` -
/// `static` in C with one call site, so a plain `unsafe fn`; C 2649's 1024-byte `msgbuf` is the
/// port's array, C 2652's `UNINIT` member is zeroed instead (PORTING.md 1.5), C 2654-2656 and
/// C 2658's `action` is the mirror's enumeration, C 2687's `char *z = msgbuf` is the port's
/// pointer into the array, and C 2735's `*func = …` stores the item through the caller's pointer.
/// C: static GtkWidget *
/// C: xg_get_file_with_chooser (struct frame *f,
/// C: 			  char *prompt,
/// C: 			  char *default_filename,
/// C: 			  bool mustmatch_p, bool only_dir_p,
/// C: 			  xg_get_file_func *func)
#[cfg (feature = "use_gtk")]
unsafe fn xg_get_file_with_chooser (f: *mut frame, prompt: *mut c_char,
				    default_filename: *mut c_char,
				    mustmatch_p: bool, only_dir_p: bool,
				    func: *mut xg_get_file_func) -> *mut GtkWidget
{
  let mut msgbuf: [c_char; 1024] = [0; 1024];                           // C 2649

  let filewin: *mut GtkWidget;                                         // C 2651
  let wtoggle: *mut GtkWidget;
  let wbox: *mut GtkWidget;
  /* C leaves `wmessage` UNINIT (PORTING.md 1.5); C 2696 stores it under C 2685's guard, which is
     exactly C 2701's guard, so the null is never read.  */
  let mut wmessage: *mut GtkWidget = std::ptr::null_mut ();             // C 2652
  let gwin: *mut GtkWindow = GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f));   // C 2653
  let mut action: GtkFileChooserAction = if mustmatch_p                 // C 2654
    { GTK_FILE_CHOOSER_ACTION_OPEN } else { GTK_FILE_CHOOSER_ACTION_SAVE };   // C 2655-2656

  if only_dir_p                                                         // C 2658
    { action = GTK_FILE_CHOOSER_ACTION_SELECT_FOLDER; }                 // C 2659

  filewin = gtk_file_chooser_dialog_new (prompt, gwin, action,          // C 2661-2662
					 XG_TEXT_CANCEL! ().as_ptr (), GTK_RESPONSE_CANCEL,
					 (if mustmatch_p || only_dir_p   // C 2663
					  { XG_TEXT_OPEN! ().as_ptr () }
					  else { XG_TEXT_OK! ().as_ptr () }),   // C 2664
					 GTK_RESPONSE_OK,
					 std::ptr::null_mut::<c_void> ());   // C 2666
  gtk_file_chooser_set_local_only (GTK_FILE_CHOOSER! (filewin), TRUE);  // C 2667

  wbox = gtk_box_new! (GTK_ORIENTATION_VERTICAL, 0);                    // C 2669
  gtk_box_set_homogeneous (GTK_BOX! (wbox), FALSE);                     // C 2670
  gtk_widget_show (wbox);                                               // C 2671
  wtoggle = gtk_check_button_new_with_label (c"Show hidden files.".as_ptr ());   // C 2672

  g_object_set (G_OBJECT! (filewin) as gpointer, c"show-hidden".as_ptr (),   // C 2674
		x_gtk_show_hidden_files as gboolean,
		std::ptr::null_mut::<c_void> ());
  gtk_toggle_button_set_active (GTK_TOGGLE_BUTTON! (wtoggle),           // C 2676
				x_gtk_show_hidden_files as gboolean);   // C 2677

  gtk_widget_show (wtoggle);                                            // C 2679
  g_signal_connect! (G_OBJECT! (wtoggle), c"clicked".as_ptr (),         // C 2680
		     xg_toggle_visibility_cb, filewin as gpointer);     // C 2681
  g_signal_connect! (G_OBJECT! (filewin), c"notify".as_ptr (),          // C 2682
		     xg_toggle_notify_cb, wtoggle as gpointer);         // C 2683

  if x_gtk_file_dialog_help_text                                        // C 2685
    {
      let mut z: *mut c_char = msgbuf.as_mut_ptr ();                     // C 2687
      /* C 2688-2689's note, carried as C's own text at its position.  */
      /* C: /* Gtk+ 2.10 has the file name text entry box integrated in the dialog.
	 C:    Show the C-l help text only for versions < 2.10.  */  */
      if gtk_check_version (2, 10, 0) != 0 && action != GTK_FILE_CHOOSER_ACTION_SAVE   // C 2690
	{ z = stpcpy (z, c"\nType C-l to display a file name text entry box.\n".as_ptr ()); }   // C 2691
      /* C 2692-2694's three literals are one string in C; the port writes the concatenation
	 as one `c"…"` (the port has no adjacent-literal concatenation).  */
      strcpy (z, c"\nIf you don't like this file selector, use the corresponding\nkey binding or customize use-file-dialog to turn it off.".as_ptr ());   // C 2692-2694

      wmessage = gtk_label_new (msgbuf.as_ptr ());                       // C 2696
      gtk_widget_show (wmessage);                                        // C 2697
    }

  gtk_box_pack_start (GTK_BOX! (wbox), wtoggle, FALSE, FALSE, 0);        // C 2700
  if x_gtk_file_dialog_help_text                                         // C 2701
    { gtk_box_pack_start (GTK_BOX! (wbox), wmessage, FALSE, FALSE, 0); }   // C 2702
  gtk_file_chooser_set_extra_widget (GTK_FILE_CHOOSER! (filewin), wbox);   // C 2703

  if !default_filename.is_null ()                                        // C 2705
    {
      let mut file: Lisp_Object;                                         // C 2707
      let mut utf8_filename: *mut c_char;                                // C 2708

      file = build_string (default_filename);                            // C 2710

      /* C 2712-2713's note, carried as C's own text at its position.  */
      /* C: /* File chooser does not understand ~/... in the file name.  It must be
	 C:    an absolute name starting with /.  */  */
      if *default_filename != b'/' as c_char                             // C 2714
	{ file = Fexpand_file_name (file, Qnil ()); }                    // C 2715

      utf8_filename = SSDATA (ENCODE_UTF_8 (file));                      // C 2717
      if !NILP (Ffile_directory_p (file))                                // C 2718
	{
	  gtk_file_chooser_set_current_folder (GTK_FILE_CHOOSER! (filewin),   // C 2719
					       utf8_filename);           // C 2720
	}
      else
	{
	  gtk_file_chooser_set_filename (GTK_FILE_CHOOSER! (filewin),      // C 2723
					 utf8_filename);                 // C 2724
	  if action == GTK_FILE_CHOOSER_ACTION_SAVE                        // C 2725
	    {
	      let mut cp: *mut c_char = strrchr (utf8_filename, b'/' as c_int);   // C 2727
	      if !cp.is_null () { cp = cp.add (1); }                         // C 2728
	      else { cp = utf8_filename; }                                   // C 2729
	      gtk_file_chooser_set_current_name (GTK_FILE_CHOOSER! (filewin), cp);   // C 2730
	    }
	}
    }

  *func = Some (xg_get_file_name_from_chooser);                          // C 2735
  filewin                                                               // C 2736
}

/* C 2739's `#ifdef HAVE_GTK_FILE_SELECTION_NEW` - the `have_gtk_file_selection_new` feature (the
   same one C 2571's `xg_uses_old_file_dialog` pair carries).  */
/* C 2741-2742's comment above `xg_get_file_name_from_selector`, carried as C's own text.  */
/* C: /* Return the selected file for file selector dialog W.
   C:    The returned string must be free:d.  */  */

/// C 2744-2749: `static char *xg_get_file_name_from_selector (GtkWidget *w)` - `static` in C, and
/// C 2784 stores its address, so `unsafe extern "C" fn`; C 2748's `xstrdup` is `include/lisp.rs`
/// 4226's row.
/// C: static char *
/// C: xg_get_file_name_from_selector (GtkWidget *w)
#[cfg (all (feature = "use_gtk", feature = "have_gtk_file_selection_new"))]
unsafe extern "C" fn xg_get_file_name_from_selector (w: *mut GtkWidget) -> *mut c_char
{
  let filesel: *mut GtkFileSelection = GTK_FILE_SELECTION! (w);         // C 2747
  xstrdup (gtk_file_selection_get_filename (filesel))                   // C 2748
}

/* C 2751-2759's comment above `xg_get_file_with_selection`, carried as C's own text.  */
/* C: /* Create a file selection dialog.
   C:    F is the current frame.
   C:    PROMPT is a prompt to show to the user.  May not be NULL.
   C:    DEFAULT_FILENAME is a default selection to be displayed.  May be NULL.
   C:    If MUSTMATCH_P, the returned file name must be an existing
   C:    file.  *FUNC is set to a function that can be used to retrieve the
   C:    selected file name from the returned widget.

   C:    Returns the created widget.  */  */

/// C 2761-2787: `static GtkWidget *xg_get_file_with_selection (struct frame *f, char *prompt,
/// char *default_filename, bool mustmatch_p, bool only_dir_p, xg_get_file_func *func)` -
/// `static` in C with one call site (C 2823), so a plain `unsafe fn`; C 2775's single-statement
/// `if` is the port's braced one, C 2780's `filesel->selection_entry` is the member the mirror
/// names (its offset is UNVERIFIED, `## Owed` 6), and C 2784's `*func = …` stores the item.
/// C: static GtkWidget *
/// C: xg_get_file_with_selection (struct frame *f,
/// C:                             char *prompt,
/// C:                             char *default_filename,
/// C:                             bool mustmatch_p, bool only_dir_p,
/// C:                             xg_get_file_func *func)
#[cfg (all (feature = "use_gtk", feature = "have_gtk_file_selection_new"))]
unsafe fn xg_get_file_with_selection (f: *mut frame, prompt: *mut c_char,
				      default_filename: *mut c_char,
				      mustmatch_p: bool, only_dir_p: bool,
				      func: *mut xg_get_file_func) -> *mut GtkWidget
{
  let filewin: *mut GtkWidget;                                          // C 2768
  let filesel: *mut GtkFileSelection;                                   // C 2769

  filewin = gtk_file_selection_new (prompt);                            // C 2771
  filesel = GTK_FILE_SELECTION! (filewin);                              // C 2772

  if !default_filename.is_null ()                                       // C 2774
    { gtk_file_selection_set_filename (filesel, default_filename); }    // C 2775

  if mustmatch_p                                                        // C 2777
    {
      /* C 2779's note, carried as C's own text at its position.  */
      /* C: /* The selection_entry part of filesel is not documented.  */  */
      gtk_widget_set_sensitive ((*filesel).selection_entry, FALSE);      // C 2780
      gtk_file_selection_hide_fileop_buttons (filesel);                  // C 2781
    }

  *func = Some (xg_get_file_name_from_selector);                         // C 2784

  filewin                                                               // C 2786
}

/* C 2790-2801's comment above `xg_get_file_name`, carried as C's own text.  */
/* C: /* Read a file name from the user using a file dialog, either the old
   C:    file selection dialog, or the new file chooser dialog.  Which to use
   C:    depends on what the GTK version used has, and what the value of
   C:    gtk-use-old-file-dialog.
   C:    F is the current frame.
   C:    PROMPT is a prompt to show to the user.  May not be NULL.
   C:    DEFAULT_FILENAME is a default selection to be displayed.  May be NULL.
   C:    If MUSTMATCH_P, the returned file name must be an existing
   C:    file.

   C:    Returns a file name or NULL if no file was selected.
   C:    The returned string must be freed by the caller.  */  */

/// C 2803-2842: `char *xg_get_file_name (struct frame *f, char *prompt, char *default_filename,
/// bool mustmatch_p, bool only_dir_p)` - non-`static`, so `#[unsafe(no_mangle)]` with the C ABI.
/// C 2815-2818's `#ifdef HAVE_PGTK` guard is the `have_pgtk` feature and C 2817's `error` is
/// `include/lisp.rs` 3824's variadic; C 2820-2832's `#ifdef HAVE_GTK_FILE_SELECTION_NEW` pair is
/// the same feature as the two functions above; C 2810/2811's `0` are the port's null pointer and
/// null string, C 2813's `func` is `None` until one of the two arms stores an item, and C 2838's
/// `(*func) (w)` is the port's `(func.unwrap ()) (w)`.
/// C: char *
/// C: xg_get_file_name (struct frame *f,
/// C:                   char *prompt,
/// C:                   char *default_filename,
/// C:                   bool mustmatch_p,
/// C:                   bool only_dir_p)
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_get_file_name (f: *mut frame, prompt: *mut c_char,
					   default_filename: *mut c_char,
					   mustmatch_p: bool, only_dir_p: bool) -> *mut c_char
{
  let mut w: *mut GtkWidget = std::ptr::null_mut ();                    // C 2810
  let mut fn_: *mut c_char = std::ptr::null_mut ();                     // C 2811
  let mut filesel_done: c_int = 0;                                      // C 2812
  let mut func: xg_get_file_func = None;                                // C 2813

  /* C 2815's `#ifdef HAVE_PGTK`.  */
  #[cfg (feature = "have_pgtk")]
  { if FRAME_GTK_OUTER_WIDGET! (f).is_null ()                           // C 2816
      { error (c"Can't open dialog from child frames".as_ptr ()); } }   // C 2817

  /* C 2820's `#ifdef HAVE_GTK_FILE_SELECTION_NEW`.  */
  #[cfg (feature = "have_gtk_file_selection_new")]
  {
    if xg_uses_old_file_dialog ()                                       // C 2822
      {
	w = xg_get_file_with_selection (f, prompt, default_filename,    // C 2823
					mustmatch_p, only_dir_p, (&raw mut func));   // C 2824
      }
    else
      {
	w = xg_get_file_with_chooser (f, prompt, default_filename,      // C 2826
				      mustmatch_p, only_dir_p, (&raw mut func));   // C 2827
      }
  }
  #[cfg (not (feature = "have_gtk_file_selection_new"))]
  {
    w = xg_get_file_with_chooser (f, prompt, default_filename,          // C 2830
				  mustmatch_p, only_dir_p, (&raw mut func));   // C 2831
  }

  gtk_widget_set_name (w, c"emacs-filedialog".as_ptr ());               // C 2834

  filesel_done = xg_dialog_run (f, w);                                  // C 2836
  if filesel_done == GTK_RESPONSE_OK                                    // C 2837
    { fn_ = (func.unwrap ()) (w); }                                     // C 2838

  gtk_widget_destroy (w);                                               // C 2840
  fn_                                                                   // C 2841
}

/* C 2844-2846's "GTK font chooser" banner, carried as C's own text.  */
/* C: /***********************************************************************
   C:                       GTK font chooser
   C:  ***********************************************************************/  */

/* C 2848's `#ifdef HAVE_FREETYPE`: the whole font-chooser half below sits inside it (its `#endif`
   is C 3002), so every item here carries `have_freetype` beside the file gate - the way C 1666's
   own `xg_get_font` declaration does.  */
/* C 2850's `#ifdef HAVE_GTK3` opens here and C 2881's `#endif` closes it; the names of that arm
   are the mirror's GTK3/Pango surface (`include/gtk.rs`, P-90 (2)).  C 2859's
   `#if PANGO_VERSION_CHECK (1, 36, 7)` had no name, so this slice registers
   `pango_version_ge_1_36_7`; it decides one step of C 2856-2869's chain, so the function stands as
   the tree's two-`fn` arm pair (Deviation 3's shape), each arm keeping C's chain whole.  */

/// C 2852-2870: `static Lisp_Object xg_weight_to_symbol (PangoWeight w)` - `static` in C with one
/// call site (C 2976), so a plain `unsafe fn`; C's chained conditional is the port's `if`/`else if`
/// chain with the same steps in the same order, and C's own trailing comments name each step's
/// nominal weight.  The twelve `PANGO_WEIGHT_*` names are the mirror's placeholders (no Pango tree
/// on this machine).
/// C: static
/// C: Lisp_Object xg_weight_to_symbol (PangoWeight w)
#[cfg (all (feature = "use_gtk", feature = "have_freetype", feature = "have_gtk3",
	    feature = "pango_version_ge_1_36_7"))]
unsafe fn xg_weight_to_symbol (w: PangoWeight) -> Lisp_Object
{
  if w <= PANGO_WEIGHT_THIN { Qthin () }                          // C 2856 /* 100 */
  else if w <= PANGO_WEIGHT_ULTRALIGHT { Qultra_light () }        // C 2857 /* 200 */
  else if w <= PANGO_WEIGHT_LIGHT { Qlight () }                   // C 2858 /* 300 */
  else if w <= PANGO_WEIGHT_SEMILIGHT { Qsemi_light () }          // C 2860 /* 350 */
  else if w <= PANGO_WEIGHT_BOOK { Qbook () }                     // C 2862 /* 380 */
  else if w <= PANGO_WEIGHT_NORMAL { Qnormal () }                 // C 2863 /* 400 */
  else if w <= PANGO_WEIGHT_MEDIUM { Qmedium () }                 // C 2864 /* 500 */
  else if w <= PANGO_WEIGHT_SEMIBOLD { Qsemi_bold () }            // C 2865 /* 600 */
  else if w <= PANGO_WEIGHT_BOLD { Qbold () }                     // C 2866 /* 700 */
  else if w <= PANGO_WEIGHT_ULTRABOLD { Qultra_bold () }          // C 2867 /* 800 */
  else if w <= PANGO_WEIGHT_HEAVY { Qblack () }                   // C 2868 /* 900 */
  else { Qultra_heavy () }                                        // C 2869 /* 1000 */
}

/// C 2852-2870's other arm: C 2859-2861's `PANGO_WEIGHT_SEMILIGHT` step is the only text the
/// version condition removes, so this arm is C's chain without it.
#[cfg (all (feature = "use_gtk", feature = "have_freetype", feature = "have_gtk3"))]
#[cfg (not (feature = "pango_version_ge_1_36_7"))]
unsafe fn xg_weight_to_symbol (w: PangoWeight) -> Lisp_Object
{
  if w <= PANGO_WEIGHT_THIN { Qthin () }                          // C 2856 /* 100 */
  else if w <= PANGO_WEIGHT_ULTRALIGHT { Qultra_light () }        // C 2857 /* 200 */
  else if w <= PANGO_WEIGHT_LIGHT { Qlight () }                   // C 2858 /* 300 */
  else if w <= PANGO_WEIGHT_BOOK { Qbook () }                     // C 2862 /* 380 */
  else if w <= PANGO_WEIGHT_NORMAL { Qnormal () }                 // C 2863 /* 400 */
  else if w <= PANGO_WEIGHT_MEDIUM { Qmedium () }                 // C 2864 /* 500 */
  else if w <= PANGO_WEIGHT_SEMIBOLD { Qsemi_bold () }            // C 2865 /* 600 */
  else if w <= PANGO_WEIGHT_BOLD { Qbold () }                     // C 2866 /* 700 */
  else if w <= PANGO_WEIGHT_ULTRABOLD { Qultra_bold () }          // C 2867 /* 800 */
  else if w <= PANGO_WEIGHT_HEAVY { Qblack () }                   // C 2868 /* 900 */
  else { Qultra_heavy () }                                        // C 2869 /* 1000 */
}

/// C 2872-2879: `static Lisp_Object xg_style_to_symbol (PangoStyle s)` - `static` in C with one
/// call site (C 2977), so a plain `unsafe fn`; C's chain is the port's `if`/`else if`, and C 2878's
/// fall-through `Qnormal` is the port's final `else`.
/// C: static
/// C: Lisp_Object xg_style_to_symbol (PangoStyle s)
#[cfg (all (feature = "use_gtk", feature = "have_freetype", feature = "have_gtk3"))]
unsafe fn xg_style_to_symbol (s: PangoStyle) -> Lisp_Object
{
  if s == PANGO_STYLE_OBLIQUE { Qoblique () }                     // C 2876
  else if s == PANGO_STYLE_ITALIC { Qitalic () }                  // C 2877
  else { Qnormal () }                                             // C 2878
}

/* C 2881's `#endif /* HAVE_GTK3 */` and C 2883's second blank line.  */

/// C 2884: `static char *x_last_font_name;` - the file-scope object `extract-abi.py` counts under
/// `## File-scope objects` and the one this slice retires from the ledger's
/// `missing file-scope object` rows.  C's static storage starts zeroed, which is the port's null
/// initialiser (PORTING.md 1.5's static-storage shape).
#[cfg (all (feature = "use_gtk", feature = "have_freetype"))]
static mut x_last_font_name: *mut c_char = std::ptr::null_mut ();   // C 2884

/* C 2886's `#ifdef HAVE_GTK3` (its `#endif` is C 2899).  */

/* C 2895's `font_is_ignored` (font.h 861: `extern bool font_is_ignored (const char *name,
   ptrdiff_t namelen);`) - the port defines it in `src/font.rs` 3592, which `include!`s the
   font.h mirror (`src/font.rs` 87), so the mirror cannot carry the prototype without a
   duplicate item in that unit (`dupstring`'s class above); the declaration stands here and
   the ledger's Owed names it.  */
#[cfg (all (feature = "use_gtk", feature = "have_freetype", feature = "have_gtk3"))]
unsafe extern "C" { fn font_is_ignored (name: *const c_char, namelen: ptrdiff_t) -> bool; }

/// C 2887-2898: `static gboolean xg_font_filter (const PangoFontFamily *family, const
/// PangoFontFace *face, gpointer data)` - `static` in C, but C 2927 passes its address to
/// `gtk_font_chooser_set_filter_func`, so the port defines it `unsafe extern "C" fn` (the
/// `dialog_delete_callback` shape above).  C 2892's `(PangoFontFamily *)family` cast is the
/// prototype's own non-const parameter, C 2893's `strlen` is `lib/include/string.rs` 28's and its
/// `ptrdiff_t` result is `include/lisp.rs` 55's `isize`, C 2895-2897's `if (…) return FALSE;
/// return TRUE;` is the port's `if`/`else` expression, and the two parameters C's body does not
/// read keep C's names (the `dialog_delete_callback` shape).
/// C: static gboolean
/// C: xg_font_filter (const PangoFontFamily *family,
/// C:                 const PangoFontFace *face,
/// C:                 gpointer data)
#[cfg (all (feature = "use_gtk", feature = "have_freetype", feature = "have_gtk3"))]
unsafe extern "C" fn xg_font_filter (family: *const PangoFontFamily,
				     face: *const PangoFontFace,   // C 2889
				     data: gpointer) -> gboolean   // C 2890
{
  let name: *const c_char
    = pango_font_family_get_name (family as *mut PangoFontFamily);   // C 2892
  let namelen: ptrdiff_t = strlen (name) as ptrdiff_t;               // C 2893

  if font_is_ignored (name, namelen) { FALSE } else { TRUE }         // C 2895-2897
}

/* C 2980's `dupstring` (lisp.h 5555, `alloc.c`) - C 2980 is this file's only call site;
   it is a same-program function of `alloc.c` that no mirror carries yet, so the four
   units that already call it declare it themselves (`src/term.rs` 384-385's shape).  The
   declaration belongs in `include/lisp.rs`; the ledger's Owed names that.  */
#[cfg (all (feature = "use_gtk", feature = "have_freetype"))]
unsafe extern "C" { fn dupstring (ptr: *mut *mut c_char, string: *const c_char); }

/* C 2901-2909's comment above `xg_get_font`, carried as C's own text.  */
/* C: /* Pop up a GTK font selector and return the name of the font the user
   C:    selects, as a C string.  The returned font name follows GTK's own
   C:    format:

   C:    `FAMILY [VALUE1 VALUE2] SIZE'

   C:    This can be parsed using font_parse_fcname in font.c.
   C:    DEFAULT_NAME, if non-null, is the default font name;
   C:    it might be updated in place.  */  */

/// C 2911-3001: `Lisp_Object xg_get_font (struct frame *f, char *default_name)` - non-`static`, so
/// `#[unsafe(no_mangle)]` with the C ABI, and C 2929/2943's assignment to the parameter is the
/// port's `mut`.  C 2918-2921's `#ifdef HAVE_PGTK` guard is the `have_pgtk` feature and C 2920's
/// `error` is `include/lisp.rs` 3824's variadic; C 2923-2924's `gtk_font_chooser_dialog_new` is
/// the mirror's macro form (GTK3's function behind it, the GTK2 arm's C 110-112 macro in this
/// unit) and C 2924's `GTK_WINDOW` is the mirror's cast; C 2926-2928, C 2947-2954 and C 2961-2996
/// are the `have_gtk3` pairs - C 2953 is the GTK2 arm's `gtk_font_chooser_set_font` macro (C
/// 115-117) and C 2987-2988 the GTK2 `gtk_font_selection_dialog_get_font_name`; C 2931-2932's note
/// is carried as C's own text; C 2933/2937/2939's byte arguments are C's `'-'`, its digit test and
/// its `' '` (`strrchr`, `c_isdigit`, the store); C 2942-2943's read and C 2980's
/// `dupstring (&x_last_font_name, …)` are the file-scope object above, whose address the port
/// takes with `&raw mut` (its `static mut` form).  C 2980's `dupstring` is lisp.h 5555's
/// (`alloc.c`), which no mirror carries yet - the four units that already call it declare it
/// themselves (`src/term.rs` 384-385's shape); the declaration stands above and the ledger's
/// Owed names it.
/// C: Lisp_Object
/// C: xg_get_font (struct frame *f, char *default_name)
#[cfg (all (feature = "use_gtk", feature = "have_freetype"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_get_font (f: *mut frame, mut default_name: *mut c_char)
  -> Lisp_Object
{
  let w: *mut GtkWidget;                                               // C 2914
  let mut done: c_int = 0;                                             // C 2915
  let mut font: Lisp_Object = Qnil ();                                 // C 2916

  /* C 2918's `#ifdef HAVE_PGTK`.  */
  #[cfg (feature = "have_pgtk")]
  { if FRAME_GTK_OUTER_WIDGET! (f).is_null ()                          // C 2919
      { error (c"Can't open dialog from child frames".as_ptr ()); } }  // C 2920

  w = gtk_font_chooser_dialog_new! (c"Pick a font".as_ptr (),          // C 2923
				    GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f)));   // C 2924

  /* C 2926's `#ifdef HAVE_GTK3`.  */
  #[cfg (feature = "have_gtk3")]
  { gtk_font_chooser_set_filter_func (GTK_FONT_CHOOSER! (w),           // C 2927
				      /* C's second argument is `xg_font_filter`, whose own
					 declarator makes the two pointers const where GTK's
					 `PangoFontFilterFunc` does not; C converts silently, so the
					 port spells the conversion out (PORTING.md 1.4).  */
				      Some (core::mem::transmute::<
					      *const (),
					      unsafe extern "C" fn (
						*mut PangoFontFamily, *mut PangoFontFace,
						gpointer) -> gboolean> (xg_font_filter as *const ())),
				      std::ptr::null_mut (), None); }      // C 2927
  if !default_name.is_null ()                                          // C 2929
    {
      /* Convert fontconfig names to Gtk names, i.e. remove - before
	 number */                                                     // C 2931-2932
      let p: *mut c_char = strrchr (default_name, b'-' as c_int);      // C 2933
      if !p.is_null ()                                                 // C 2934
	{
	  let mut ep: *mut c_char = p.offset (1);                      // C 2936
	  while c_isdigit (*ep as c_int)                               // C 2937
	    { ep = ep.add (1); }                                       // C 2938
	  if *ep == 0 { *p = b' ' as c_char; }                         // C 2939
	}
    }
  else if !x_last_font_name.is_null ()                                 // C 2942
    { default_name = x_last_font_name; }                               // C 2943

  if !default_name.is_null ()                                          // C 2945
    {
      #[cfg (feature = "have_gtk3")]
      {
	let desc: *mut PangoFontDescription
	  = pango_font_description_from_string (default_name);         // C 2948-2949
	gtk_font_chooser_set_font_desc (GTK_FONT_CHOOSER! (w), desc);  // C 2950
	pango_font_description_free (desc);                            // C 2951
      }
      #[cfg (not (feature = "have_gtk3"))]
      { gtk_font_chooser_set_font! (GTK_FONT_CHOOSER! (w), default_name); }   // C 2953
    }

  gtk_widget_set_name (w, c"emacs-fontdialog".as_ptr ());              // C 2957
  done = xg_dialog_run (f, w);                                         // C 2958
  if done == GTK_RESPONSE_OK                                           // C 2959
    {
      /* C 2961's `#ifdef HAVE_GTK3`.  */
      #[cfg (feature = "have_gtk3")]
      {
	/* Use the GTK3 font chooser.  */                              // C 2962
	let desc: *mut PangoFontDescription
	  = gtk_font_chooser_get_font_desc (GTK_FONT_CHOOSER! (w));    // C 2963-2964

	if !desc.is_null ()                                            // C 2966
	  {
	    let family: *const c_char
	      = pango_font_description_get_family (desc);              // C 2968
	    let size: gint = pango_font_description_get_size (desc);    // C 2969
	    let weight: PangoWeight
	      = pango_font_description_get_weight (desc);               // C 2970
	    let style: PangoStyle
	      = pango_font_description_get_style (desc);                // C 2971

	    font = CALLN! (Ffont_spec,                                  // C 2973
			   QCfamily (), build_string (family),           // C 2974
			   QCsize (), make_float (pango_units_to_double (size)),   // C 2975
			   QCweight (), xg_weight_to_symbol (weight),    // C 2976
			   QCslant (), xg_style_to_symbol (style));      // C 2977

	    let font_desc_str: *mut c_char
	      = pango_font_description_to_string (desc);               // C 2979
	    dupstring ((&raw mut x_last_font_name), font_desc_str);    // C 2980
	    g_free (font_desc_str as gpointer);                        // C 2981
	    pango_font_description_free (desc);                        // C 2982
	  }
      }
      /* C 2985's `#else /* Use old font selector, which just returns the font name.  */`.  */
      #[cfg (not (feature = "have_gtk3"))]
      {
	let font_name: *mut c_char
	  = gtk_font_selection_dialog_get_font_name (GTK_FONT_CHOOSER! (w));   // C 2987-2988

	if !font_name.is_null ()                                       // C 2990
	  {
	    font = build_string (font_name);                           // C 2992
	    g_free (x_last_font_name as gpointer);                     // C 2993
	    x_last_font_name = font_name;                              // C 2994
	  }
      }
    }

  gtk_widget_destroy (w);                                              // C 2999
  font                                                                 // C 3000
}
/* C 3002's `#endif /* HAVE_FREETYPE */`.  */


/* C 3003-3004's two blanks and C 3005's form feed, carried at C's own position.  */
/* C 3006-3008's "Menu functions." banner, carried as C's own text.  */
/* C: /***********************************************************************
   C: 	                Menu functions.
   C:  ***********************************************************************/  */

/* C 3010-3012's comment above `MENU_ITEM_NAME`, carried as C's own text.  */
/* C: /* The name of menu items that can be used for customization.  Since GTK
   C:    RC files are very crude and primitive, we have to set this on all
   C:    menu item names so a user can easily customize menu items.  */  */

/// C 3014: `#define MENU_ITEM_NAME "emacs-menuitem"` - the name C 3230-3232 gives every widget
/// of a menu item.  C's macro is a string literal and the port keeps that form - the
/// `&CStr` shape this file already gives its own keys (`TB_INFO_KEY` at C 132 and
/// `EMACS_CLASS` at C 7), which is also what `extract-abi.py`'s constant comparison reads,
/// since the `*const c_char` the sibling units use for their keys is a pointer where C's is
/// the string's own bytes; the three call sites below therefore take C's argument as
/// `MENU_ITEM_NAME.as_ptr ()`.
#[cfg (feature = "use_gtk")]
pub const MENU_ITEM_NAME: &core::ffi::CStr = c"emacs-menuitem";

/* ----------------------------------------------------------------------------------------------
   The declarations this section takes from `gtkutil.h`, `xterm.h` and `termhooks.h`.

   `gtkutil.h`'s mirror (`femacs/src/include/gtkutil.rs`) is a placeholder: its ledger records
   the P-08 decision that the header's whole body (C 24-243) is dead text under the frozen
   configuration, so its names stand in the unit at their first use - the shape C 619's
   `xg_list_node` above already has, and the shape `src/pgtkmenu.rs` 147-170 and `src/xmenu.rs`
   822-846 already use for two of these three records.  P-72 rule 4 and the ledger's Owed name
   the move-back: one `include/gtkutil.rs` body carrying each name once, with the consumers'
   copies deleted.  That round also has to reconcile `src/xmenu.rs`'s copy of
   `xg_menu_cb_data`, whose first member is `f` where gtkutil.h 63-72 puts the `xg_list_node`
   `ptrs` head - a wrong layout for a record gtkutil.c itself allocates, and one the ledger's
   Owed records.
   ---------------------------------------------------------------------------------------------- */

/// C: gtkutil.h 49: `#define XG_ITEM_DATA "emacs_menuitem"` - the key C 3177 reads the menu
/// item's callback record with.
#[cfg (feature = "use_gtk")]
pub const XG_ITEM_DATA: *const c_char = c"emacs_menuitem".as_ptr ();

/// C: gtkutil.h 63-72: `typedef struct xg_menu_cb_data_ { xg_list_node ptrs; struct frame *f;
/// Lisp_Object menu_bar_vector; int menu_bar_items_used; GCallback highlight_cb; int ref_count;
/// } xg_menu_cb_data;` - C 3035-3052 writes every member, C 3073-3076 rewrites four of them and
/// C 3086-3093 reads `ref_count`.  The head member is this unit's C 619 copy of gtkutil.h
/// 52-56, and `GCallback` is `include/gtk.rs` 93's (glib's `gclosure.h` 92, on this machine).
#[cfg (feature = "use_gtk")]
#[repr(C)]
pub struct xg_menu_cb_data
{
  pub ptrs: xg_list_node,                  // gtkutil.h 65: `xg_list_node  ptrs;`
  pub f: *mut frame,                       // gtkutil.h 67: `struct frame  *f;`
  pub menu_bar_vector: Lisp_Object,        // gtkutil.h 68: `Lisp_Object   menu_bar_vector;`
  pub menu_bar_items_used: c_int,          // gtkutil.h 69: `int           menu_bar_items_used;`
  pub highlight_cb: GCallback,             // gtkutil.h 71: `GCallback     highlight_cb;`
  pub ref_count: c_int,                    // gtkutil.h 72: `int           ref_count;`
}

/// C: gtkutil.h 75-84: `typedef struct xg_menu_item_cb_data_ { xg_list_node ptrs; gulong
/// select_id; Lisp_Object help; gpointer call_data; xg_menu_cb_data *cl_data; }
/// xg_menu_item_cb_data;` - C 3110/3153 use `ptrs`, C 3112-3113 and C 3180 read `help`, and
/// C 3180/3183 read `cl_data`.  `gulong` is `include/gtk.rs` 56's alias of `c_ulong`.
#[cfg (feature = "use_gtk")]
#[repr(C)]
pub struct xg_menu_item_cb_data
{
  pub ptrs: xg_list_node,                  // gtkutil.h 77: `xg_list_node  ptrs;`
  pub select_id: c_ulong,                  // gtkutil.h 79: `gulong        select_id;`
  pub help: Lisp_Object,                   // gtkutil.h 80: `Lisp_Object   help;`
  pub call_data: gpointer,                 // gtkutil.h 81: `gpointer	call_data;`
  pub cl_data: *mut xg_menu_cb_data,       // gtkutil.h 82: `xg_menu_cb_data *cl_data;`
}

/* C 3017-3018's comment above the first list, carried as C's own text.  */
/* C: /* Linked list of all allocated struct xg_menu_cb_data.  Used for marking
   C:    during GC.  The next member points to the items.  */  */
/// C 3019: `static xg_list_node xg_menu_cb_list;` - the object the ledger's
/// `missing file-scope object` rows name, and the list C 3047 inserts into and C 3091 removes
/// from.  C's static storage starts zeroed, which the port writes out (PORTING.md 1.5's
/// static-storage shape).
#[cfg (feature = "use_gtk")]
static mut xg_menu_cb_list: xg_list_node                                    // C 3019
  = xg_list_node { prev: std::ptr::null_mut (), next: std::ptr::null_mut () };

/* C 3021-3022's comment above the second list, carried as C's own text.  */
/* C: /* Linked list of all allocated struct xg_menu_item_cb_data.  Used for marking
   C:    during GC.  The next member points to the items.  */  */
/// C 3023: `static xg_list_node xg_menu_item_cb_list;` - C 3154 removes from it and C 3339 (the
/// next slice) inserts into it.
#[cfg (feature = "use_gtk")]
static mut xg_menu_item_cb_list: xg_list_node                               // C 3023
  = xg_list_node { prev: std::ptr::null_mut (), next: std::ptr::null_mut () };

/* C 3025-3033's comment above `make_cl_data`, carried as C's own text.  */
/* C: /* Allocate and initialize CL_DATA if NULL, otherwise increase ref_count.
   C:    F is the frame CL_DATA will be initialized for.
   C:    HIGHLIGHT_CB is the callback to call when entering/leaving menu items.

   C:    The menu bar and all sub menus under the menu bar in a frame
   C:    share the same structure, hence the reference count.

   C:    Returns CL_DATA if CL_DATA is not NULL,  or a pointer to a newly
   C:    allocated xg_menu_cb_data if CL_DATA is NULL.  */  */

/// C 3035-3053: `static xg_menu_cb_data *make_cl_data (xg_menu_cb_data *cl_data, struct frame
/// *f, GCallback highlight_cb)` - `static` in C and its address is never taken, so a plain
/// `unsafe fn`.  C 3038's `if (! cl_data)` writes the parameter, which is the port's `mut`;
/// C 3040's `sizeof *cl_data` is the port's `size_of`, C 3047's two `&` operands are the
/// `&raw mut` forms of the two file-scope/record places, and C 3050's `cl_data->ref_count++`
/// is the port's `+= 1`.
/// C: static xg_menu_cb_data *
/// C: make_cl_data (xg_menu_cb_data *cl_data, struct frame *f, GCallback highlight_cb)
#[cfg (feature = "use_gtk")]
unsafe fn make_cl_data (mut cl_data: *mut xg_menu_cb_data, f: *mut frame,
			highlight_cb: GCallback) -> *mut xg_menu_cb_data
{
  if cl_data.is_null ()                                                 // C 3038
    {
      cl_data = xmalloc (core::mem::size_of::<xg_menu_cb_data> ())      // C 3040
	as *mut xg_menu_cb_data;
      (*cl_data).f = f;                                                 // C 3041
      (*cl_data).menu_bar_vector = (*f).menu_bar_vector;                // C 3042
      (*cl_data).menu_bar_items_used = (*f).menu_bar_items_used;        // C 3043
      (*cl_data).highlight_cb = highlight_cb;                           // C 3044
      (*cl_data).ref_count = 0;                                         // C 3045

      xg_list_insert ((&raw mut xg_menu_cb_list),
		      (&raw mut (*cl_data).ptrs));                      // C 3047
    }

  (*cl_data).ref_count += 1;                                            // C 3050

  cl_data                                                               // C 3052
}

/* C 3055-3064's comment above `update_cl_data`, carried as C's own text.  */
/* C: /* Update CL_DATA with values from frame F and with HIGHLIGHT_CB.
   C:    HIGHLIGHT_CB is the callback to call when entering/leaving menu items.

   C:    When the menu bar is updated, menu items may have been added and/or
   C:    removed, so menu_bar_vector and menu_bar_items_used change.  We must
   C:    then update CL_DATA since it is used to determine which menu
   C:    item that is invoked in the menu.
   C:    HIGHLIGHT_CB could change, there is no check that the same
   C:    function is given when modifying a menu bar as was given when
   C:    creating the menu bar.  */  */

/// C 3066-3078: `static void update_cl_data (xg_menu_cb_data *cl_data, struct frame *f,
/// GCallback highlight_cb)` - `static`, address never taken, so a plain `unsafe fn`; C 3071's
/// guard keeps the four stores off a null pointer in both C and the port.
/// C: static void
/// C: update_cl_data (xg_menu_cb_data *cl_data,
/// C:                 struct frame *f,
/// C:                 GCallback highlight_cb)
#[cfg (feature = "use_gtk")]
unsafe fn update_cl_data (cl_data: *mut xg_menu_cb_data, f: *mut frame, highlight_cb: GCallback)
{
  if ! cl_data.is_null ()                                               // C 3071
    {
      (*cl_data).f = f;                                                 // C 3073
      (*cl_data).menu_bar_vector = (*f).menu_bar_vector;                // C 3074
      (*cl_data).menu_bar_items_used = (*f).menu_bar_items_used;        // C 3075
      (*cl_data).highlight_cb = highlight_cb;                           // C 3076
    }
}

/* C 3080-3081's comment above `unref_cl_data`, carried as C's own text.  */
/* C: /* Decrease reference count for CL_DATA.
   C:    If reference count is zero, free CL_DATA.  */  */

/// C 3083-3095: `static void unref_cl_data (xg_menu_cb_data *cl_data)` - `static,` address
/// never taken, so a plain `unsafe fn`; C 3086's two tests are the port's null check and the
/// same `> 0`, C 3088's `--` is `-= 1`, and C 3092's `xfree` takes the `*mut c_void` the
/// port's allocator declares.
/// C: static void
/// C: unref_cl_data (xg_menu_cb_data *cl_data)
#[cfg (feature = "use_gtk")]
unsafe fn unref_cl_data (cl_data: *mut xg_menu_cb_data)
{
  if ! cl_data.is_null () && (*cl_data).ref_count > 0                   // C 3086
    {
      (*cl_data).ref_count -= 1;                                        // C 3088
      if (*cl_data).ref_count == 0                                      // C 3089
	{
	  xg_list_remove ((&raw mut xg_menu_cb_list),
			  (&raw mut (*cl_data).ptrs));                  // C 3091
	  xfree (cl_data as *mut c_void);                                   // C 3092
	}
    }
}

/* C 3097's comment above `xg_mark_data`, carried as C's own text.  */
/* C: /* Function that marks all lisp data during GC.  */  */

/// C 3099-3142: `void xg_mark_data (void)` - non-`static` (gtkutil.h 232 declares it and
/// `alloc.c`'s GC calls it), so `#[unsafe(no_mangle)]` with the C ABI.  C 3105/3108's two
/// `for` heads are the port's `while` with C's update step at the loop's end (PORTING.md 2.2),
/// C 3106/3110's casts are the port's `as`, C 3116's `FOR_EACH_FRAME` is `include/lisp.rs`'s
/// macro form, C 3120's bare pointer test is the port's null check, C 3122-3124's
/// `g_object_get_data` result takes C's own conversion, and C 3134-3139's `#ifndef HAVE_PGTK`
/// arm reads the quit event whose `.kind` bitfield is the port's `input_event_bits!` accessor
/// (PORTING.md P-80) over the object declared below.
/// C: void
/// C: xg_mark_data (void)
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_mark_data ()
{
  let mut iter: *mut xg_list_node;                                      // C 3102
  let mut rest: Lisp_Object;                                            // C 3103
  let mut frame: Lisp_Object;

  iter = xg_menu_cb_list.next;                                          // C 3105
  while ! iter.is_null ()                                               // C 3105
    {
      mark_object ((*(iter as *mut xg_menu_cb_data)).menu_bar_vector);   // C 3106
      iter = (*iter).next;                                              // C 3105 (the `for` step)
    }

  iter = xg_menu_item_cb_list.next;                                     // C 3108
  while ! iter.is_null ()                                               // C 3108
    {
      let cb_data: *mut xg_menu_item_cb_data
	= iter as *mut xg_menu_item_cb_data;                            // C 3110

      if ! NILP ((*cb_data).help)                                       // C 3112
	{ mark_object ((*cb_data).help); }                              // C 3113
      iter = (*iter).next;                                              // C 3108 (the `for` step)
    }

  FOR_EACH_FRAME! (rest, frame, {                                       // C 3116
      let f: *mut frame = XFRAME (frame);                               // C 3118

      if (FRAME_X_P (f) || FRAME_PGTK_P (f))                            // C 3120
	  && ! FRAME_GTK_OUTER_WIDGET! (f).is_null ()
	{
	  let tbinfo: *mut xg_frame_tb_info
	    = g_object_get_data (G_OBJECT! (FRAME_GTK_OUTER_WIDGET! (f)),
				 TB_INFO_KEY.as_ptr ()) as *mut xg_frame_tb_info;   // C 3122-3124
	  if ! tbinfo.is_null ()                                        // C 3125
	    {
	      mark_object ((*tbinfo).last_tool_bar);                    // C 3127
	      mark_object ((*tbinfo).style);                            // C 3128
	    }
	}
    });

  /* C 3133's `#ifndef HAVE_PGTK`.  */
  #[cfg (not (feature = "have_pgtk"))]
  {
    if input_event_bits! (kind, (&raw mut xg_pending_quit_event)) != NO_EVENT   // C 3134
      {
	eassert! (input_event_bits! (kind, (&raw mut xg_pending_quit_event))
		  == ASCII_KEYSTROKE_EVENT);                            // C 3136

	mark_object (xg_pending_quit_event.frame_or_window);            // C 3138
	mark_object (xg_pending_quit_event.arg);                        // C 3139
      }
  }
}

/* `mark_object` (lisp.h 4436, `alloc.c`) and `xg_pending_quit_event` (xterm.h 2012, defined in
   `src/xterm.rs` 769 - `xterm.c` 815) are same-program declarations no mirror carries:
   `include/lisp.rs` carries `mark_objects` alone, and the xterm.h mirror leaves the object to
   the unit that defines it (its own `xterm_globals` module).  Six units already declare
   `mark_object` this way (`src/eval.rs` 77, `src/bytecode.rs` 104 and the rest) and the
   ledger's Owed names both gaps.  */
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  pub fn mark_object (obj: Lisp_Object);                                // lisp.h 4436
  #[cfg (not (feature = "have_pgtk"))]
  pub static mut xg_pending_quit_event: input_event;                    // xterm.h 2012
}

/* `input_event_bits!` (termhooks.h's `input_event` bitfield accessor, PORTING.md P-80): every
   terminal unit carries its own copy of the four-arm accessor over
   `include/termhooks.rs`'s `INPUT_EVENT_KIND_MASK`/`INPUT_EVENT_PART_SHIFT` (`src/xterm.rs`
   1650-1658's shape), and C 3134/3136 are this unit's two reads.  */
#[cfg (feature = "use_gtk")]
macro_rules! input_event_bits {
  (kind, $e:expr) => { ((*$e).bits & INPUT_EVENT_KIND_MASK) as event_kind };
  (kind, $e:expr, $v:expr) => {
    (*$e).bits = ((*$e).bits & !INPUT_EVENT_KIND_MASK) | ((($v) as u32) & INPUT_EVENT_KIND_MASK); };
  (part, $e:expr) => { ((*$e).bits >> INPUT_EVENT_PART_SHIFT) as c_int };
  (part, $e:expr, $v:expr) => {
    (*$e).bits = ((*$e).bits & INPUT_EVENT_KIND_MASK)
                 | (((($v) as u32) & INPUT_EVENT_KIND_MASK) << INPUT_EVENT_PART_SHIFT); };
}

/* C 3144-3146's comment above `menuitem_destroy_callback`, carried as C's own text.  */
/* C: /* Callback called when a menu item is destroyed.  Used to free data.
   C:    W is the widget that is being destroyed (not used).
   C:    CLIENT_DATA points to the xg_menu_item_cb_data associated with the W.  */  */

/// C 3148-3157: `static void menuitem_destroy_callback (GtkWidget *w, gpointer client_data)` -
/// `static` in C, but C 3393 (the next slice) takes its address for `g_signal_connect`, so the
/// port defines it `unsafe extern "C" fn` (the `dialog_delete_callback` shape above).  C 3153's
/// implicit `gpointer` conversion is the port's `as`, C 3151's pointer test is the null check,
/// and the unread parameter keeps C's name.
/// C: static void
/// C: menuitem_destroy_callback (GtkWidget *w, gpointer client_data)
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn menuitem_destroy_callback (w: *mut GtkWidget, client_data: gpointer)
{
  if ! client_data.is_null ()                                           // C 3151
    {
      let data: *mut xg_menu_item_cb_data
	= client_data as *mut xg_menu_item_cb_data;                     // C 3153
      xg_list_remove ((&raw mut xg_menu_item_cb_list),
		      (&raw mut (*data).ptrs));                         // C 3154
      xfree (data as *mut c_void);                                       // C 3155
    }
}

/* C 3159-3164's comment above `menuitem_highlight_callback`, carried as C's own text.  */
/* C: /* Callback called when the pointer enters/leaves a menu item.
   C:    W is the parent of the menu item.
   C:    EVENT is either an enter event or leave event.
   C:    CLIENT_DATA is not used.

   C:    Returns FALSE to tell GTK to keep processing this event.  */  */

/// C 3166-3189: `static gboolean menuitem_highlight_callback (GtkWidget *w, GdkEventCrossing
/// *event, gpointer client_data)` - `static`, but C 3418 (the next slice) takes its address for
/// `g_signal_connect`, so `unsafe extern "C" fn`.  C 3171's uninitialised `GdkEvent ev` is the
/// port's zeroed local (PORTING.md 1.5), C 3175's `&ev` is `&raw mut`, C 3177's
/// `g_object_get_data` result takes C's conversion, C 3182's `0` is the null pointer and C
/// 3183's cast is the `GCallback`-to-`GtkCallback` transmute this file already uses for the
/// reverse direction (C 2344's device); C 3184's `(*func) (…)` is the port's `unwrap ()` call,
/// as C 2838's is.
/// C: static gboolean
/// C: menuitem_highlight_callback (GtkWidget *w,
/// C:                              GdkEventCrossing *event,
/// C:                              gpointer client_data)
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn menuitem_highlight_callback (w: *mut GtkWidget,
						  event: *mut GdkEventCrossing,
						  client_data: gpointer) -> gboolean
{
  let mut ev: GdkEvent = core::mem::zeroed ();                          // C 3171
  let subwidget: *mut GtkWidget;                                        // C 3172
  let data: *mut xg_menu_item_cb_data;                                  // C 3173

  ev.crossing = *event;                                                  // C 3175
  subwidget = gtk_get_event_widget ((&raw mut ev));                     // C 3176
  data = g_object_get_data (G_OBJECT! (subwidget), XG_ITEM_DATA)        // C 3177
    as *mut xg_menu_item_cb_data;
  if ! data.is_null ()                                                  // C 3178
    {
      if ! NILP ((*data).help)                                          // C 3180
	  && (*((*data).cl_data)).highlight_cb.is_some ()
	{
	  let call_data: gpointer
	    = if (*event).r#type == GDK_LEAVE_NOTIFY
		{ std::ptr::null_mut () } else { data as gpointer };    // C 3182
	  let func: GtkCallback
	    = core::mem::transmute::<GCallback, GtkCallback> ((*((*data).cl_data)).highlight_cb);   // C 3183
	  (func.unwrap ()) (subwidget, call_data);                      // C 3184
	}
    }

  FALSE                                                                 // C 3188
}

/* C 3191-3193's comment above `menu_destroy_callback`, carried as C's own text.  */
/* C: /* Callback called when a menu is destroyed.  Used to free data.
   C:    W is the widget that is being destroyed (not used).
   C:    CLIENT_DATA points to the xg_menu_cb_data associated with W.  */  */

/// C 3195-3199: `static void menu_destroy_callback (GtkWidget *w, gpointer client_data)` -
/// `static`, but C 3468 (a later slice) takes its address for `g_signal_connect`, so
/// `unsafe extern "C" fn`.  C 3198's implicit conversion to `xg_menu_cb_data *` is the port's
/// `as`, and both parameters keep C's names.
/// C: static void
/// C: menu_destroy_callback (GtkWidget *w, gpointer client_data)
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn menu_destroy_callback (w: *mut GtkWidget, client_data: gpointer)
{
  unref_cl_data (client_data as *mut xg_menu_cb_data);                  // C 3198
}

/* ----------------------------------------------------------------------------------------------
   The GTK/GDK/GLib names the two builders below need and no mirror carries.

   Four units that `include!` `include/gtk.rs` already carry their own copies of them
   (`src/pgtkmenu.rs` 212-227, `src/xmenu.rs` 776-791, `src/xwidget.rs` 300/408 and
   `src/pgtkterm.rs`), so the mirror cannot take these names without an `E0428` in those
   translation units; the move-back to `include/gtk.rs` with all five copies deleted is one
   round, and the ledger's Owed names it (P-90 ①/②).  **No GTK or GDK tree exists on this
   machine**, so every prototype here is `UNVERIFIED` and every enumerator is a placeholder
   (P-88 (2)) - except `GSList`, which is GLib's and therefore real.
   ---------------------------------------------------------------------------------------------- */

/// C: gtk/gtk.h: `typedef void (*GtkCallback) (GtkWidget *widget, gpointer data);` - the type
/// C 3183 casts the highlight callback to and C 3184 calls through.  **UNVERIFIED**.
#[cfg (feature = "use_gtk")]
pub type GtkCallback = Option<unsafe extern "C" fn (widget: *mut GtkWidget, data: gpointer)>;
/// C: gtk/gtkcheckmenuitem.h: `typedef struct _GtkCheckMenuItem GtkCheckMenuItem;` - the type of
/// `GTK_CHECK_MENU_ITEM`'s result and of `gtk_check_menu_item_set_active`'s parameter
/// (C 3274/3282).  **UNVERIFIED**.
#[cfg (feature = "use_gtk")]
#[repr(C)]
pub struct GtkCheckMenuItem
{
  _private: [u8; 0],
}
/// C: gtk/gtkradiomenuitem.h: `typedef struct _GtkRadioMenuItem GtkRadioMenuItem;` - the type of
/// `GTK_RADIO_MENU_ITEM`'s result and of `gtk_radio_menu_item_get_group`'s parameter (C 3280).
/// **UNVERIFIED**.
#[cfg (feature = "use_gtk")]
#[repr(C)]
pub struct GtkRadioMenuItem
{
  _private: [u8; 0],
}
/// C: gtk/gtkcheckmenuitem.h and gtk/gtkradiomenuitem.h: `#define GTK_CHECK_MENU_ITEM(obj)` /
/// `#define GTK_RADIO_MENU_ITEM(obj)` - C 3274/3280/3282's two checked casts, each keeping the
/// macro's name and its result type (the `src/pgtkmenu.rs` 220-227 and `src/xmenu.rs` 788-791
/// shapes); the `G_TYPE_CHECK_INSTANCE_CAST` chain is owed, as the mirror's other casts are.
#[cfg (feature = "use_gtk")]
macro_rules! GTK_CHECK_MENU_ITEM {
  ($o:expr) => { ($o) as *mut GtkCheckMenuItem };
}
#[cfg (feature = "use_gtk")]
macro_rules! GTK_RADIO_MENU_ITEM {
  ($o:expr) => { ($o) as *mut GtkRadioMenuItem };
}
/// C: glib/gslist.h 39 and 41-45: `typedef struct _GSList GSList;` and `struct _GSList {
/// gpointer data; GSList *next; };` - the radio group C 3255's `GSList **group` threads through
/// the builders.  **VERIFIED**: GLib is on this machine
/// (`/opt/homebrew/include/glib-2.0/glib/gslist.h`), so the record is the header's own layout
/// and the four assertions are the `_GList` shape's (`include/gtk.rs` 60-75).
#[cfg (feature = "use_gtk")]
pub type GSList = _GSList;
#[cfg (feature = "use_gtk")]
#[repr(C)]
#[derive (Clone, Copy)]
pub struct _GSList
{
  pub data: gpointer,        // gslist.h 43: `gpointer data;`
  pub next: *mut _GSList,    // gslist.h 44: `GSList *next;`
}
#[cfg (feature = "use_gtk")]
const _: () = core::assert! (core::mem::size_of::<_GSList> () == 16);
#[cfg (feature = "use_gtk")]
const _: () = core::assert! (core::mem::align_of::<_GSList> () == 8);
#[cfg (feature = "use_gtk")]
const _: () = core::assert! (core::mem::offset_of! (_GSList, data) == 0);
#[cfg (feature = "use_gtk")]
const _: () = core::assert! (core::mem::offset_of! (_GSList, next) == 8);
/// C: gdk/gdktypes.h: `GDK_LEAVE_NOTIFY` - the `GdkEventType` member C 3182's conditional tests.
/// **No GDK tree exists on this machine**, so the value is a **placeholder**; it is distinct
/// from every other member of `include/gtk.rs`'s set and it is the value `src/xwidget.rs` 300
/// already carries for the same enumerator (the `src/xwidget.rs` 495-520 rule).
#[cfg (feature = "use_gtk")]
pub const GDK_LEAVE_NOTIFY: GdkEventType = 8;         // placeholder, not GDK's value

/// C: gtk/gtkmenuitem.h, gtk/gtkcheckmenuitem.h and gtk/gtkradiomenuitem.h: the nine
/// constructors, accessors and the container call C 3272-3291 spends.  Every prototype is
/// `UNVERIFIED`.
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  /// C 3272: `if (utf8_key) w = gtk_check_menu_item_new ();`
  /// C: gtk/gtkcheckmenuitem.h: `GtkWidget *gtk_check_menu_item_new (void);`
  pub fn gtk_check_menu_item_new () -> *mut GtkWidget;
  /// C 3273: `else w = gtk_check_menu_item_new_with_label (utf8_label);`
  /// C: gtk/gtkcheckmenuitem.h: `GtkWidget *gtk_check_menu_item_new_with_label (const gchar
  /// *label);`
  pub fn gtk_check_menu_item_new_with_label (label: *const gchar) -> *mut GtkWidget;
  /// C 3274/3282: `gtk_check_menu_item_set_active (GTK_CHECK_MENU_ITEM (w), …);`
  /// C: gtk/gtkcheckmenuitem.h: `void gtk_check_menu_item_set_active (GtkCheckMenuItem
  /// *check_menu_item, gboolean is_active);`
  pub fn gtk_check_menu_item_set_active (check_menu_item: *mut GtkCheckMenuItem,
					 is_active: gboolean);
  /// C 3278: `if (utf8_key) w = gtk_radio_menu_item_new (*group);`
  /// C: gtk/gtkradiomenuitem.h: `GtkWidget *gtk_radio_menu_item_new (GSList *group);`
  pub fn gtk_radio_menu_item_new (group: *mut GSList) -> *mut GtkWidget;
  /// C 3279: `else w = gtk_radio_menu_item_new_with_label (*group, utf8_label);`
  /// C: gtk/gtkradiomenuitem.h: `GtkWidget *gtk_radio_menu_item_new_with_label (GSList *group,
  /// const gchar *label);`
  pub fn gtk_radio_menu_item_new_with_label (group: *mut GSList,
					     label: *const gchar) -> *mut GtkWidget;
  /// C 3280: `*group = gtk_radio_menu_item_get_group (GTK_RADIO_MENU_ITEM (w));`
  /// C: gtk/gtkradiomenuitem.h: `GSList *gtk_radio_menu_item_get_group (GtkRadioMenuItem
  /// *radio_menu_item);`
  pub fn gtk_radio_menu_item_get_group (radio_menu_item: *mut GtkRadioMenuItem)
    -> *mut GSList;
  /// C 3287: `if (utf8_key) w = gtk_menu_item_new ();`
  /// C: gtk/gtkmenuitem.h: `GtkWidget *gtk_menu_item_new (void);`
  pub fn gtk_menu_item_new () -> *mut GtkWidget;
  /// C 3288: `else w = gtk_menu_item_new_with_label (utf8_label);`
  /// C: gtk/gtkmenuitem.h: `GtkWidget *gtk_menu_item_new_with_label (const gchar *label);`
  pub fn gtk_menu_item_new_with_label (label: *const gchar) -> *mut GtkWidget;
}

/* C 3201-3204's comment above `make_widget_for_menu_item`, carried as C's own text.  */
/* C: /* Make a GTK widget that contains both UTF8_LABEL and UTF8_KEY (both
   C:    must be non-NULL) and can be inserted into a menu item.

   C:    Returns the GtkHBox.  */  */

/// C 3206-3235: `static GtkWidget *make_widget_for_menu_item (const char *utf8_label, const char
/// *utf8_key)` - `static` in C and its address is never taken, so a plain `unsafe fn`.  C
/// 3218-3226's `#if GTK_CHECK_VERSION (3, 14, 0)` pair is the `gtk_check_version_ge_3_14`
/// feature (C 2419's twin, registered by the third slice), the two `gtk_misc_set_alignment`
/// arguments C writes as `0.0, 0.5` are the mirror's `f32` parameters (glib.h 198's `gfloat`),
/// and C 3230-3232's `MENU_ITEM_NAME` is the constant above.
/// C: static GtkWidget *
/// C: make_widget_for_menu_item (const char *utf8_label, const char *utf8_key)
#[cfg (feature = "use_gtk")]
unsafe fn make_widget_for_menu_item (utf8_label: *const c_char, utf8_key: *const c_char)
  -> *mut GtkWidget
{
  let wlbl: *mut GtkWidget;                                             // C 3209
  let wkey: *mut GtkWidget;                                             // C 3210
  let wbox: *mut GtkWidget;                                             // C 3211

  wbox = gtk_box_new! (GTK_ORIENTATION_HORIZONTAL, 0);                  // C 3213
  gtk_box_set_homogeneous (GTK_BOX! (wbox), FALSE);                     // C 3214
  wlbl = gtk_label_new (utf8_label);                                    // C 3215
  wkey = gtk_label_new (utf8_key);                                      // C 3216

  /* C 3218's `#if GTK_CHECK_VERSION (3, 14, 0)`.  */
  #[cfg (feature = "gtk_check_version_ge_3_14")]
  {
    gtk_widget_set_halign (wlbl, GTK_ALIGN_START);                      // C 3219
    gtk_widget_set_valign (wlbl, GTK_ALIGN_CENTER);                     // C 3220
    gtk_widget_set_halign (wkey, GTK_ALIGN_START);                      // C 3221
    gtk_widget_set_valign (wkey, GTK_ALIGN_CENTER);                     // C 3222
  }
  #[cfg (not (feature = "gtk_check_version_ge_3_14"))]
  {
    gtk_misc_set_alignment (GTK_MISC! (wlbl), 0.0, 0.5);                // C 3224
    gtk_misc_set_alignment (GTK_MISC! (wkey), 0.0, 0.5);                // C 3225
  }
  gtk_box_pack_start (GTK_BOX! (wbox), wlbl, TRUE, TRUE, 0);            // C 3227
  gtk_box_pack_start (GTK_BOX! (wbox), wkey, FALSE, FALSE, 0);          // C 3228

  gtk_widget_set_name (wlbl, MENU_ITEM_NAME.as_ptr ());                // C 3230
  gtk_widget_set_name (wkey, MENU_ITEM_NAME.as_ptr ());                // C 3231
  gtk_widget_set_name (wbox, MENU_ITEM_NAME.as_ptr ());                // C 3232

  wbox                                                                  // C 3234
}

/* C 3237-3249's comment above `make_menu_item`, carried as C's own text.  */
/* C: /* Make and return a menu item widget with the key to the right.
   C:    UTF8_LABEL is the text for the menu item (GTK uses UTF8 internally).
   C:    UTF8_KEY is the text representing the key binding.
   C:    ITEM is the widget_value describing the menu item.

   C:    GROUP is an in/out parameter.  If the menu item to be created is not
   C:    part of any radio menu group, *GROUP contains NULL on entry and exit.
   C:    If the menu item to be created is part of a radio menu group, on entry
   C:    *GROUP contains the group to use, or NULL if this is the first item
   C:    in the group.  On exit, *GROUP contains the radio item group.

   C:    Unfortunately, keys don't line up as nicely as in Motif,
   C:    but the macOS version doesn't either, so I guess that is OK.  */  */

/// C 3251-3300: `static GtkWidget *make_menu_item (const char *utf8_label, const char
/// *utf8_key, widget_value *item, GSList **group)` - `static`, address never taken, so a plain
/// `unsafe fn`.  C 3264's write to the parameter is the port's `mut` and its `" "` literal is
/// the port's one-element `c" "`, C 3258's `= 0` is the null pointer, C 3274's and C 3282's
/// `item->selected` is the mirror's `bool` promoted to `gboolean` (C's own usual conversion),
/// and C 3294-3297's `#ifdef HAVE_PGTK` arm reads `widget_value`'s help through `NILP`/`SSDATA`
/// as the file's other arms do.
/// C: static GtkWidget *
/// C: make_menu_item (const char *utf8_label,
/// C:                 const char *utf8_key,
/// C:                 widget_value *item,
/// C:                 GSList **group)
#[cfg (feature = "use_gtk")]
unsafe fn make_menu_item (mut utf8_label: *const c_char, utf8_key: *const c_char,
			  item: *mut widget_value, group: *mut *mut GSList) -> *mut GtkWidget
{
  let w: *mut GtkWidget;                                                // C 3257
  let mut wtoadd: *mut GtkWidget = std::ptr::null_mut ();               // C 3258

  /* It has been observed that some menu items have a NULL name field.
     This will lead to this function being called with a NULL utf8_label.
     GTK crashes on that so we set a blank label.  Why there is a NULL
     name remains to be investigated.  */                               // C 3260-3263
  if utf8_label.is_null () { utf8_label = c" ".as_ptr (); }            // C 3264

  if ! utf8_key.is_null ()                                              // C 3266
    { wtoadd = make_widget_for_menu_item (utf8_label, utf8_key); }      // C 3267

  if (*item).button_type == BUTTON_TYPE_TOGGLE                          // C 3269
    {
      *group = std::ptr::null_mut ();                                   // C 3271
      if ! utf8_key.is_null () { w = gtk_check_menu_item_new (); }       // C 3272
      else { w = gtk_check_menu_item_new_with_label (utf8_label); }      // C 3273
      gtk_check_menu_item_set_active (GTK_CHECK_MENU_ITEM! (w),          // C 3274
				      (*item).selected as gboolean);
    }
  else if (*item).button_type == BUTTON_TYPE_RADIO                       // C 3276
    {
      if ! utf8_key.is_null () { w = gtk_radio_menu_item_new (*group); }   // C 3278
      else { w = gtk_radio_menu_item_new_with_label (*group, utf8_label); }   // C 3279
      *group = gtk_radio_menu_item_get_group (GTK_RADIO_MENU_ITEM! (w));   // C 3280
      if (*item).selected                                               // C 3281
	{ gtk_check_menu_item_set_active (GTK_CHECK_MENU_ITEM! (w), TRUE); }   // C 3282
    }
  else
    {
      *group = std::ptr::null_mut ();                                   // C 3286
      if ! utf8_key.is_null () { w = gtk_menu_item_new (); }             // C 3287
      else { w = gtk_menu_item_new_with_label (utf8_label); }            // C 3288
    }

  if ! wtoadd.is_null ()                                                // C 3291
    { gtk_container_add (GTK_CONTAINER! (w), wtoadd); }
  if ! (*item).enabled                                                  // C 3292
    { gtk_widget_set_sensitive (w, FALSE); }

  /* C 3294's `#ifdef HAVE_PGTK`.  */
  #[cfg (feature = "have_pgtk")]
  { if ! NILP ((*item).help)                                            // C 3295
      { gtk_widget_set_tooltip_text (w, SSDATA ((*item).help)); } }      // C 3296

  w                                                                     // C 3299
}

/* C 3301's blank and C 3302-3314's comment above `xg_create_one_menuitem`, carried as C's own
   text.  (The row table's slice-6 entry ends at C 3301: this comment belongs to the function
   below and is carried here.)  */
/* C: /* Create a menu item widget, and connect the callbacks.
   C:    ITEM describes the menu item.
   C:    F is the frame the created menu belongs to.
   C:    SELECT_CB is the callback to use when a menu item is selected.
   C:    HIGHLIGHT_CB is the callback to call when entering/leaving menu items.
   C:    CL_DATA points to the callback data to be used for this menu.
   C:    GROUP is an in/out parameter.  If the menu item to be created is not
   C:    part of any radio menu group, *GROUP contains NULL on entry and exit.
   C:    If the menu item to be created is part of a radio menu group, on entry
   C:    *GROUP contains the group to use, or NULL if this is the first item
   C:    in the group.  On exit, *GROUP contains the radio item group.

   C:    Returns the created GtkWidget.  */  */

/// C 3316-3363: `static GtkWidget *xg_create_one_menuitem (widget_value *item, struct frame *f,
/// GCallback select_cb, GCallback highlight_cb, xg_menu_cb_data *cl_data, GSList **group)` -
/// `static` and its address is never taken, so a plain `unsafe fn`.  C 3329/3330's
/// `get_utf8_string` is this file's own (C 655-729), C 3334/3335's `g_free` takes C's pointer
/// through the port's `*mut c_void`, C 3337's `sizeof *cb_data` is the port's `size_of`,
/// C 3346-3348's four-argument `g_signal_connect` is the mirror's `g_signal_connect!` with C's
/// `cb_data` cast to the `gpointer` its data argument takes, and C 3358-3359's `g_signal_connect`
/// passes the *variable* `select_cb` - which the port's macro would wrap a second time in
/// `G_CALLBACK!` (that macro needs a function item: `E0605`, measured in slice 3) - so that one
/// call stands in the macro's own expansion, its `gulong` result being what `select_id` holds.
/// C: static GtkWidget *
/// C: xg_create_one_menuitem (widget_value *item,
/// C:                         struct frame *f,
/// C:                         GCallback select_cb,
/// C:                         GCallback highlight_cb,
/// C:                         xg_menu_cb_data *cl_data,
/// C:                         GSList **group)
#[cfg (feature = "use_gtk")]
unsafe fn xg_create_one_menuitem (item: *mut widget_value, f: *mut frame, select_cb: GCallback,
				  highlight_cb: GCallback, cl_data: *mut xg_menu_cb_data,
				  group: *mut *mut GSList) -> *mut GtkWidget
{
  let utf8_label: *mut c_char;                                          // C 3324
  let utf8_key: *mut c_char;                                            // C 3325
  let w: *mut GtkWidget;                                                // C 3326
  let cb_data: *mut xg_menu_item_cb_data;                               // C 3327

  utf8_label = get_utf8_string ((*item).name);                          // C 3329
  utf8_key = get_utf8_string ((*item).key);                             // C 3330

  w = make_menu_item (utf8_label, utf8_key, item, group);               // C 3332

  if ! utf8_label.is_null () { g_free (utf8_label as gpointer); }       // C 3334
  if ! utf8_key.is_null () { g_free (utf8_key as gpointer); }           // C 3335

  cb_data = xmalloc (core::mem::size_of::<xg_menu_item_cb_data> ())     // C 3337
    as *mut xg_menu_item_cb_data;

  xg_list_insert ((&raw mut xg_menu_item_cb_list),
		  (&raw mut (*cb_data).ptrs));                          // C 3339

  (*cb_data).select_id = 0;                                             // C 3341
  (*cb_data).help = (*item).help;                                       // C 3342
  (*cb_data).cl_data = cl_data;                                         // C 3343
  (*cb_data).call_data = (*item).call_data;                             // C 3344

  g_signal_connect! (G_OBJECT! (w), c"destroy".as_ptr (),               // C 3346-3348
		     menuitem_destroy_callback,
		     cb_data as gpointer);                              // C 3349

  /* Put cb_data in widget, so we can get at it when modifying menubar  */   // C 3351
  g_object_set_data (G_OBJECT! (w), XG_ITEM_DATA, cb_data as gpointer);   // C 3352

  /* final item, not a submenu  */                                      // C 3354
  if ! (*item).call_data.is_null () && (*item).contents.is_null ()      // C 3355
    {
      if select_cb.is_some ()                                           // C 3357
	{
	  (*cb_data).select_id                                          // C 3358
	    = g_signal_connect_data (G_OBJECT! (w) as gpointer,
				     c"activate".as_ptr (), select_cb,
				     cb_data as gpointer, None,
				     0 as GConnectFlags);                   // C 3359
	}
    }

  w                                                                     // C 3362
}

/* C 3365's `#ifdef HAVE_PGTK` (its `#endif` is C 3382).  */
/// C 3366-3381: `static gboolean menu_bar_button_pressed_cb (GtkWidget *widget, GdkEvent *event,
/// gpointer user_data)` - `static` in C, but C 3447-3448 takes its address for
/// `g_signal_connect`, so the port defines it `unsafe extern "C" fn` (the callback shape above).
/// C 3370's `struct frame *f = user_data` is C's implicit conversion, C 3372-3373's
/// `event->button.button`/`event->button.window` are the mirror union's `button` member
/// (`include/gtk.rs` 1131-1146), C 3374's `!popup_activated ()` is the port's `== 0` over
/// the int dispextern.h 3879 declares, and C 3376/3377's true are C's own stdbool
/// values (the two declarations take `bool`), and C 3380's `false` is the `gboolean` the
/// function returns.
/// C: static gboolean
/// C: menu_bar_button_pressed_cb (GtkWidget *widget, GdkEvent *event,
/// C: 			    gpointer user_data)
#[cfg (all (feature = "use_gtk", feature = "have_pgtk"))]
unsafe extern "C" fn menu_bar_button_pressed_cb (widget: *mut GtkWidget, event: *mut GdkEvent,
						 user_data: gpointer) -> gboolean
{
  let f: *mut frame = user_data as *mut frame;                          // C 3370

  if (*event).button.button < 4                                         // C 3372
      && (*event).button.window != gtk_widget_get_window (widget)       // C 3373
      && popup_activated () == 0                                        // C 3374
    {
      pgtk_menu_set_in_use (true);                                      // C 3376
      set_frame_menubar (f, true);                                      // C 3377
    }

  FALSE                                                                 // C 3380
}

/// C: gtkutil.h 46: `#define XG_FRAME_DATA "emacs_frame"` - the key C 3459 puts a menu's
/// callback data on its top widget under, and C 4116/4613's the two later reads use.  C's macro
/// is a string literal; this object form is the one the same header's other consumers already
/// use for the two data keys (`src/xmenu.rs` 825, `src/pgtkmenu.rs` 150), and the name is not in
/// this file's own constant inventory.
#[cfg (feature = "use_gtk")]
pub const XG_FRAME_DATA: *const c_char = c"emacs_frame".as_ptr ();

/* C 3384-3402's comment above `create_menus`, carried as C's own text.  */
/* C: /* Create a full menu tree specified by DATA.
   C:    F is the frame the created menu belongs to.
   C:    SELECT_CB is the callback to use when a menu item is selected.
   C:    DEACTIVATE_CB is the callback to use when a sub menu is not shown anymore.
   C:    HIGHLIGHT_CB is the callback to call when entering/leaving menu items.
   C:    If POP_UP_P, create a popup menu.
   C:    If MENU_BAR_P, create a menu bar.
   C:    TOPMENU is the topmost GtkWidget that others shall be placed under.
   C:    It may be NULL, in that case we create the appropriate widget
   C:    (menu bar or menu item depending on POP_UP_P and MENU_BAR_P)
   C:    CL_DATA is the callback data we shall use for this menu, or NULL
   C:    if we haven't set the first callback yet.
   C:    NAME is the name to give to the top level menu if this function
   C:    creates it.  May be NULL to not set any name.

   C:    Returns the top level GtkWidget.  This is TOPLEVEL if TOPLEVEL is
   C:    not NULL.

   C:    This function calls itself to create submenus.  */  */

/// C 3404-3532: `static GtkWidget *create_menus (widget_value *data, struct frame *f, GCallback
/// select_cb, GCallback deactivate_cb, GCallback highlight_cb, bool pop_up_p, bool menu_bar_p,
/// GtkWidget *topmenu, xg_menu_cb_data *cl_data, const char *name)` - `static` and recursive
/// (C 3513 calls itself), so a plain `unsafe fn` whose own name is in scope.  C 3406-3414's two
/// `bool` parameters are the port's `bool`, C 3418's `= NULL` is the null pointer, C 3440-3444's
/// `#ifndef HAVE_GTK3` pair is the `have_gtk3` feature and C 3446-3449's `#ifdef HAVE_PGTK` the
/// `have_pgtk` one, C 3458's `cl_data = make_cl_data (…)` writes the parameter (the port's
/// `mut`), C 3459/3460's `cl_data` enters a `gpointer` argument by C's conversion,
/// C 3467/3471's `deactivate_cb` is a *variable* - so those two signals stand in the
/// `g_signal_connect!` macro's own expansion, as C 3359's does - C 3477's `for` head is the
/// port's `while` with C's step at the loop's end, C 3481/3482's three tests are the port's null
/// checks and the local `menu_separator_name_p` declaration below, C 3504's
/// `item->contents ? 0 : select_cb` is the port's `if`/`else` over C's null `GCallback`, and
/// C 3513-3522's recursive call passes C's three `0` arguments as the port's `false`, `false`
/// and null pointer plus the null `name`.
/// C: static GtkWidget *
/// C: create_menus (widget_value *data,
/// C:               struct frame *f,
/// C:               GCallback select_cb,
/// C:               GCallback deactivate_cb,
/// C:               GCallback highlight_cb,
/// C:               bool pop_up_p,
/// C:               bool menu_bar_p,
/// C:               GtkWidget *topmenu,
/// C:               xg_menu_cb_data *cl_data,
/// C:               const char *name)
#[cfg (feature = "use_gtk")]
unsafe fn create_menus (data: *mut widget_value, f: *mut frame, select_cb: GCallback,
			deactivate_cb: GCallback, highlight_cb: GCallback, pop_up_p: bool,
			menu_bar_p: bool, topmenu: *mut GtkWidget,
			mut cl_data: *mut xg_menu_cb_data, name: *const c_char) -> *mut GtkWidget
{
  let mut item: *mut widget_value;                                      // C 3416
  let mut wmenu: *mut GtkWidget = topmenu;                              // C 3417
  let mut group: *mut GSList = std::ptr::null_mut ();                   // C 3418

  if topmenu.is_null ()                                                 // C 3420
    {
      if ! menu_bar_p                                                   // C 3422
	{
	  wmenu = gtk_menu_new ();                                      // C 3424
	  xg_set_screen (wmenu, f);                                     // C 3425
	  /* Connect this to the menu instead of items so we get enter/leave for
	     disabled items also.  TODO:  Still does not get enter/leave for
	     disabled items in detached menus.  */                      // C 3426-3428
	  g_signal_connect! (G_OBJECT! (wmenu),                         // C 3429-3431
			     c"enter-notify-event".as_ptr (),
			     menuitem_highlight_callback,
			     std::ptr::null_mut ());                    // C 3432
	  g_signal_connect! (G_OBJECT! (wmenu),                         // C 3433-3435
			     c"leave-notify-event".as_ptr (),
			     menuitem_highlight_callback,
			     std::ptr::null_mut ());                    // C 3436
	}
      else
	{
	  /* C 3440's `#ifndef HAVE_GTK3`: the GTK2 arm's `gtk_menu_bar_new` and the GTK3 arm's
	     `emacs_menu_bar_new` (this file's own, C 182).  */
	  #[cfg (not (feature = "have_gtk3"))]
	  { wmenu = gtk_menu_bar_new (); }                              // C 3441
	  #[cfg (feature = "have_gtk3")]
	  { wmenu = emacs_menu_bar_new (); }                            // C 3443

	  /* C 3446's `#ifdef HAVE_PGTK`.  */
	  #[cfg (feature = "have_pgtk")]
	  { g_signal_connect! (G_OBJECT! (wmenu),
			       c"button-press-event".as_ptr (),        // C 3447
			       menu_bar_button_pressed_cb, f as gpointer); }   // C 3448

	  /* Set width of menu bar to a small value so it doesn't enlarge
	     a small initial frame size.  The width will be set to the
	     width of the frame later on when it is added to a container.
	     height -1: Natural height.  */                             // C 3450-3453
	  gtk_widget_set_size_request (wmenu, 1, -1);                   // C 3454
	}

      /* Put cl_data on the top menu for easier access.  */            // C 3457
      cl_data = make_cl_data (cl_data, f, highlight_cb);                // C 3458
      g_object_set_data (G_OBJECT! (wmenu), XG_FRAME_DATA,              // C 3459
			 cl_data as gpointer);
      g_signal_connect! (G_OBJECT! (wmenu), c"destroy".as_ptr (),       // C 3460
			 menu_destroy_callback, cl_data as gpointer);   // C 3461

      if ! name.is_null ()                                              // C 3463
	{ gtk_widget_set_name (wmenu, name); }                          // C 3464

      /* C 3466-3474: the `#ifndef HAVE_PGTK` pair, whose two arms differ in the signal name
	 and nowhere else; both pass the *variable* `deactivate_cb`, so both stand in the
	 `g_signal_connect!` macro's own expansion and C's final `0` is the null data.  */
      #[cfg (not (feature = "have_pgtk"))]
      {
	if deactivate_cb.is_some ()                                     // C 3467
	  { g_signal_connect_data (G_OBJECT! (wmenu) as gpointer,
				   c"selection-done".as_ptr (), deactivate_cb,
				   std::ptr::null_mut (), None,
				   0 as GConnectFlags); }               // C 3469
      }
      #[cfg (feature = "have_pgtk")]
      {
	if deactivate_cb.is_some ()                                     // C 3471
	  { g_signal_connect_data (G_OBJECT! (wmenu) as gpointer,
				   c"deactivate".as_ptr (), deactivate_cb,
				   std::ptr::null_mut (), None,
				   0 as GConnectFlags); }               // C 3473
      }
    }

  item = data;                                                          // C 3477
  while ! item.is_null ()                                               // C 3477
    {
      let mut w: *mut GtkWidget;                                        // C 3479

      if pop_up_p && (*item).contents.is_null ()                        // C 3481
	  && (*item).call_data.is_null ()                               // C 3481
	  && ! menu_separator_name_p ((*item).name)                     // C 3482
	{
	  let utf8_label: *mut c_char;                                  // C 3484
	  /* A title for a popup.  We do the same as GTK does when
	     creating titles, but it does not look good.  */            // C 3485-3486
	  group = std::ptr::null_mut ();                                // C 3487
	  utf8_label = get_utf8_string ((*item).name);                  // C 3488

	  w = gtk_menu_item_new_with_label (utf8_label);                // C 3490
	  gtk_widget_set_sensitive (w, FALSE);                          // C 3491
	  if ! utf8_label.is_null ()
	    { g_free (utf8_label as gpointer); }                        // C 3492
	}
      else if menu_separator_name_p ((*item).name)                      // C 3494
	{
	  group = std::ptr::null_mut ();                                // C 3496
	  /* GTK only have one separator type.  */                      // C 3497
	  w = gtk_separator_menu_item_new ();                           // C 3498
	}
      else
	{
	  w = xg_create_one_menuitem (item, f,                          // C 3502-3503
				      if ! (*item).contents.is_null ()   // C 3504
				      { select_cb } else { None },
				      highlight_cb, cl_data,
				      (&raw mut group));                 // C 3507

	  /* Create a possibly empty submenu for menu bar items, since some
	     themes don't highlight items correctly without it. */      // C 3509-3510
	  if ! (*item).contents.is_null () || menu_bar_p                 // C 3511
	    {
	      let submenu: *mut GtkWidget
		= create_menus ((*item).contents, f,                    // C 3513
				select_cb, deactivate_cb, highlight_cb,
				false, false, std::ptr::null_mut (),    // C 3518-3520
				cl_data, std::ptr::null ());            // C 3521-3522
	      gtk_menu_item_set_submenu (GTK_MENU_ITEM! (w), submenu);   // C 3523
	    }
	}

      gtk_menu_shell_append (GTK_MENU_SHELL! (wmenu), w);                // C 3527
      gtk_widget_set_name (w, MENU_ITEM_NAME.as_ptr ());                 // C 3528
      item = (*item).next;                                              // C 3477 (the `for` step)
    }

  wmenu                                                                 // C 3531
}

/* The three same-program declarations this slice's two functions call and no mirror carries:
   `menu_separator_name_p` (keyboard.h 473, defined in `keyboard.c` - `src/androidmenu.rs` 91,
   `src/haikumenu.rs` 107 and `src/w32menu.rs` 874 already declare it the same way),
   `popup_activated` (dispextern.h 3879, defined in `keyboard.c` - `src/androidterm.rs` 219's
   shape) and `set_frame_menubar` (frame.h 1881, defined in `xdisp.c` - `src/w32fns.rs` 2645's
   shape).  The ledger's Owed names the three mirror gaps.  */
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  pub fn menu_separator_name_p (name: *const c_char) -> bool;           // keyboard.h 473
  pub fn popup_activated () -> c_int;                                  // dispextern.h 3879
  pub fn set_frame_menubar (f: *mut frame, deep_p: bool);               // frame.h 1881
}

/* C 3534-3547's comment above `xg_create_widget`, carried as C's own text.  */
/* C: /* Create a menubar, popup menu or dialog, depending on the TYPE argument.
   C:    TYPE can be "menubar", "popup" for popup menu, or "dialog" for a dialog
   C:    with some text and buttons.
   C:    F is the frame the created item belongs to.
   C:    NAME is the name to use for the top widget.
   C:    VAL is a widget_value structure describing items to be created.
   C:    SELECT_CB is the callback to use when a menu item is selected or
   C:    a dialog button is pressed.
   C:    DEACTIVATE_CB is the callback to use when an item is deactivated.
   C:    For a menu, when a sub menu is not shown anymore, for a dialog it is
   C:    called when the dialog is popped down.
   C:    HIGHLIGHT_CB is the callback to call when entering/leaving menu items.

   C:    Returns the widget created.  */  */

/// C 3549-3597: `GtkWidget *xg_create_widget (const char *type, const char *name, struct frame
/// *f, widget_value *val, GCallback select_cb, GCallback deactivate_cb, GCallback highlight_cb)`
/// - non-`static` (gtkutil.h 96 declares it and `xmenu.c` calls it), so `#[unsafe(no_mangle)]`
/// with the C ABI; C's `type` parameter is the port's `type_` (Rust's keyword).  C 3555/3556/3558's
/// three `strcmp` tests are `lib/include/string.rs` 30's, the two locals C 3555-3556 holds are
/// the port's `bool` from `== 0`, C 3554's `= 0` is the null pointer, C 3570-3579's recursive
/// call passes C's two `0` arguments as the port's null pointers (topmenu and cl_data) plus the
/// two `bool`s and C's `name`, C 3587's `FRAME_DISPLAY_INFO (f)->xg_cursor` is the mirror's field
/// (`include/xterm.rs` 431) through the macro form this file already uses, and C 3592's
/// `fprintf` is `lib/include/stdio.rs`'s with C's own format string.
/// C: GtkWidget *
/// C: xg_create_widget (const char *type, const char *name, struct frame *f,
/// C: 		  widget_value *val, GCallback select_cb,
/// C: 		  GCallback deactivate_cb, GCallback highlight_cb)
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_create_widget (type_: *const c_char, name: *const c_char,
					   f: *mut frame, val: *mut widget_value,
					   select_cb: GCallback, deactivate_cb: GCallback,
					   highlight_cb: GCallback) -> *mut GtkWidget
{
  let mut w: *mut GtkWidget = std::ptr::null_mut ();                    // C 3554
  let menu_bar_p: bool = strcmp (type_, c"menubar".as_ptr ()) == 0;     // C 3555
  let pop_up_p: bool = strcmp (type_, c"popup".as_ptr ()) == 0;         // C 3556

  if strcmp (type_, c"dialog".as_ptr ()) == 0                           // C 3558
    {
      w = create_dialog (val, select_cb, deactivate_cb);                // C 3560
      xg_set_screen (w, f);                                             // C 3561
      gtk_window_set_transient_for (GTK_WINDOW! (w),                    // C 3562
				    GTK_WINDOW! (FRAME_GTK_OUTER_WIDGET! (f)));   // C 3563
      gtk_window_set_destroy_with_parent (GTK_WINDOW! (w), TRUE);       // C 3564
      gtk_widget_set_name (w, c"emacs-dialog".as_ptr ());               // C 3565
      gtk_window_set_modal (GTK_WINDOW! (w), TRUE);                     // C 3566
    }
  else if menu_bar_p || pop_up_p                                         // C 3568
    {
      w = create_menus ((*val).contents, f,                             // C 3570
			select_cb, deactivate_cb, highlight_cb,
			pop_up_p, menu_bar_p,                           // C 3575-3576
			std::ptr::null_mut (),                          // C 3577
			std::ptr::null_mut (),                          // C 3578
			name);                                          // C 3579

      /* Set the cursor to an arrow for popup menus when they are mapped.
	 This is done by default for menu bar menus.  */                // C 3581-3582
      if pop_up_p                                                       // C 3583
	{
	  /* Must realize so the GdkWindow inside the widget is created.  */   // C 3585
	  gtk_widget_realize (w);                                       // C 3586
	  xg_set_cursor (w, (*FRAME_DISPLAY_INFO! (f)).xg_cursor);      // C 3587
	}
    }
  else
    {
      fprintf (stderr,
	       c"bad type in xg_create_widget: %s, doing nothing\n".as_ptr (),
	       type_);                                                  // C 3592-3593
    }

  w                                                                     // C 3596
}

/* C 3599's comment above `xg_get_menu_item_label`, carried as C's own text.  */
/* C: /* Return the label for menu item WITEM.  */  */

/// C 3601-3606: `static const char *xg_get_menu_item_label (GtkMenuItem *witem)` - `static` and
/// its address is never taken, so a plain `unsafe fn`.  C 3604's `GTK_LABEL (XG_BIN_CHILD
/// (witem))` is the mirror's cast over this file's own `XG_BIN_CHILD!` (C 127), and C 3605's
/// `gtk_label_get_label` is the mirror declaration this slice adds.
/// C: static const char *
/// C: xg_get_menu_item_label (GtkMenuItem *witem)
#[cfg (feature = "use_gtk")]
unsafe fn xg_get_menu_item_label (witem: *mut GtkMenuItem) -> *const c_char
{
  let wlabel: *mut GtkLabel = GTK_LABEL! (XG_BIN_CHILD! (witem));       // C 3604
  gtk_label_get_label (wlabel)                                          // C 3605
}

/* C 3608's comment above `xg_item_label_same_p`, carried as C's own text.  */
/* C: /* Return true if the menu item WITEM has the text LABEL.  */  */

/// C 3610-3623: `static bool xg_item_label_same_p (GtkMenuItem *witem, const char *label)` -
/// `static`, address never taken, so a plain `unsafe fn`.  C 3614's `witem ? … : 0` is the port's
/// `if`/`else` over the same null test with C's `0` as the null `const char *`, and C 3616-3618's
/// nested conditional is the port's `if`/`else` whose two arms are C's own - the `strcmp` test
/// and the `!utf8_label` fall-through; C 3620's `g_free` takes C's pointer through the port's
/// `*mut c_void`.
/// C: static bool
/// C: xg_item_label_same_p (GtkMenuItem *witem, const char *label)
#[cfg (feature = "use_gtk")]
unsafe fn xg_item_label_same_p (witem: *mut GtkMenuItem, label: *const c_char) -> bool
{
  let utf8_label: *mut c_char = get_utf8_string (label);                // C 3613
  let old_label: *const c_char
    = if ! witem.is_null () { xg_get_menu_item_label (witem) }          // C 3614
      else { std::ptr::null () };

  let is_same: bool
    = if ! old_label.is_null ()                                         // C 3616
      { ! utf8_label.is_null ()                                         // C 3617
	  && strcmp (utf8_label, old_label) == 0 }
      else { utf8_label.is_null () };                                   // C 3618

  if ! utf8_label.is_null () { g_free (utf8_label as gpointer); }       // C 3620

  is_same                                                               // C 3622
}

/* C 3625's comment above `xg_destroy_widgets`, carried as C's own text.  */
/* C: /* Destroy widgets in LIST.  */  */

/// C 3627-3639: `static void xg_destroy_widgets (GList *list)` - `static`, address never taken,
/// so a plain `unsafe fn`.  C 3632's `for` head is the port's `while` with C's `g_list_next`
/// step at the loop's end (PORTING.md 2.2), C 3634's `GTK_WIDGET (iter->data)` is the mirror's
/// cast macro over the `gpointer` member (`include/gtk.rs` 68), and C 3637's `gtk_widget_destroy`
/// is the mirror entry point the other destroy sites use.
/// C: static void
/// C: xg_destroy_widgets (GList *list)
#[cfg (feature = "use_gtk")]
unsafe fn xg_destroy_widgets (list: *mut GList)
{
  let mut iter: *mut GList;                                             // C 3630

  iter = list;                                                          // C 3632
  while ! iter.is_null ()                                               // C 3632
    {
      let w: *mut GtkWidget = GTK_WIDGET! ((*iter).data);               // C 3634

      /* Destroying the widget will remove it from the container it is in.  */   // C 3636
      gtk_widget_destroy (w);                                           // C 3637
      iter = g_list_next! (iter);                                       // C 3632 (the `for` step)
    }
}

/* C 3641-3651's comment above `xg_update_menubar`, carried as C's own text.  */
/* C: /* Update the top level names in MENUBAR (i.e. not submenus).
   C:    F is the frame the menu bar belongs to.
   C:    *LIST is a list with the current menu bar names (menu item widgets).
   C:    ITER is the item within *LIST that shall be updated.
   C:    POS is the numerical position, starting at 0, of ITER in *LIST.
   C:    VAL describes what the menu bar shall look like after the update.
   C:    SELECT_CB is the callback to use when a menu item is selected.
   C:    HIGHLIGHT_CB is the callback to call when entering/leaving menu items.
   C:    CL_DATA points to the callback data to be used for this menu bar.

   C:    This function calls itself to walk through the menu bar names.  */  */

/// C 3653-3830: `static void xg_update_menubar (GtkWidget *menubar, struct frame *f, GList **list,
/// GList *iter, int pos, widget_value *val, GCallback select_cb, GCallback deactivate_cb,
/// GCallback highlight_cb, xg_menu_cb_data *cl_data)` - `static` and recursive (C 3828 calls
/// itself), so a plain `unsafe fn`; C writes `iter`, `pos` and `val` (C 3677/3678/3694-3696 and
/// the four branches below), which is the port's `mut`.  C 3665/3667/3680/3691's four tests are
/// the port's null checks and the slice-8 `xg_item_label_same_p`; C 3674's `""` is the port's
/// one-element `c""`; C 3684's `0, 1, menubar, cl_data, 0` is `false, true, menubar, cl_data` and
/// the null `name`; C 3702/3703's two `bool` locals are the port's `bool` from C's `0`;
/// C 3708-3710 and C 3718's `for` heads are the port's `while` with C's update step at the
/// loop's end (PORTING.md 2.2); C 3737/3799/3820's `while (nr-- > 0)` keeps C's post-decrement
/// inside the condition, because that decrement happens on the test that fails too (the
/// `src/xfns.rs` 4526-4528 shape); C 3730/3812's `g_object_ref` and C 3816's `g_object_unref`
/// take C's `GObject *` through the port's `gpointer`; and C 3736/3798/3819's chained
/// `*list = iter = …` is two stores of one call, which the port writes as the store and a read
/// of it back, since Rust has no chained assignment.
/// C: static void
/// C: xg_update_menubar (GtkWidget *menubar,
/// C: 		   struct frame *f,
/// C: 		   GList **list,
/// C: 		   GList *iter,
/// C: 		   int pos,
/// C: 		   widget_value *val,
/// C: 		   GCallback select_cb,
/// C: 		   GCallback deactivate_cb,
/// C: 		   GCallback highlight_cb,
/// C: 		   xg_menu_cb_data *cl_data)
#[cfg (feature = "use_gtk")]
unsafe fn xg_update_menubar (menubar: *mut GtkWidget, f: *mut frame, list: *mut *mut GList,
			     mut iter: *mut GList, mut pos: c_int,
			     mut val: *mut widget_value, select_cb: GCallback,
			     deactivate_cb: GCallback, highlight_cb: GCallback,
			     cl_data: *mut xg_menu_cb_data)
{
  if iter.is_null () && val.is_null ()                                  // C 3665
    { return; }                                                         // C 3666
  else if ! iter.is_null () && val.is_null ()                           // C 3667
    {
      /* Item(s) have been removed.  Remove all remaining items.  */     // C 3669
      xg_destroy_widgets (iter);                                        // C 3670

      /* Add a blank entry so the menubar doesn't collapse to nothing. */   // C 3672
      gtk_menu_shell_insert (GTK_MENU_SHELL! (menubar),                 // C 3673
			     gtk_menu_item_new_with_label (c"".as_ptr ()),   // C 3674
			     0);                                        // C 3675
      /* All updated.  */                                               // C 3676
      val = std::ptr::null_mut ();                                      // C 3677
      iter = std::ptr::null_mut ();                                     // C 3678
    }
  else if iter.is_null () && ! val.is_null ()                           // C 3680
    {
      /* Item(s) added.  Add all new items in one call.  */             // C 3682
      create_menus (val, f, select_cb, deactivate_cb, highlight_cb,     // C 3683
		    false, true, menubar, cl_data, std::ptr::null ());  // C 3684

      /* All updated.  */                                               // C 3686
      val = std::ptr::null_mut ();                                      // C 3687
      iter = std::ptr::null_mut ();                                     // C 3688
    }
  /* Below this neither iter or val is NULL */                          // C 3690
  else if xg_item_label_same_p (GTK_MENU_ITEM! ((*iter).data),
				(*val).name)                            // C 3691
    {
      /* This item is still the same, check next item.  */              // C 3693
      val = (*val).next;                                                // C 3694
      iter = g_list_next! (iter);                                       // C 3695
      pos += 1;                                                         // C 3696
    }
  else /* This item is changed.  */                                     // C 3698
    {
      let witem: *mut GtkMenuItem = GTK_MENU_ITEM! ((*iter).data);      // C 3700
      let mut witem2: *mut GtkMenuItem = std::ptr::null_mut ();         // C 3701
      let mut val_in_menubar: bool = false;                             // C 3702
      let mut iter_in_new_menubar: bool = false;                        // C 3703
      let mut iter2: *mut GList;                                        // C 3704
      let mut cur: *mut widget_value;                                   // C 3705

      /* See if the changed entry (val) is present later in the menu bar  */   // C 3707
      iter2 = iter;                                                     // C 3708
      while ! iter2.is_null () && ! val_in_menubar                      // C 3709
	{
	  witem2 = GTK_MENU_ITEM! ((*iter2).data);                      // C 3712
	  val_in_menubar = xg_item_label_same_p (witem2, (*val).name);   // C 3713
	  iter2 = g_list_next! (iter2);                                 // C 3710 (the `for` step)
	}

      /* See if the current entry (iter) is present later in the
	 specification for the new menu bar.  */                        // C 3716-3717
      cur = val;                                                        // C 3718
      while ! cur.is_null () && ! iter_in_new_menubar                   // C 3718
	{
	  iter_in_new_menubar = xg_item_label_same_p (witem, (*cur).name);   // C 3719
	  cur = (*cur).next;                                            // C 3718 (the `for` step)
	}

      if val_in_menubar && ! iter_in_new_menubar                        // C 3721
	{
	  let mut nr: c_int = pos;                                      // C 3723

	  /*  This corresponds to:
	        Current:  A B C
	        New:      A C
	      Remove B.  */                                             // C 3725-3728

	  g_object_ref (G_OBJECT! (witem) as gpointer);                 // C 3730
	  gtk_container_remove (GTK_CONTAINER! (menubar), GTK_WIDGET! (witem));   // C 3731
	  gtk_widget_destroy (GTK_WIDGET! (witem));                     // C 3732

	  /* Must get new list since the old changed.  */               // C 3734
	  g_list_free (*list);                                          // C 3735
	  *list = gtk_container_get_children (GTK_CONTAINER! (menubar));   // C 3736
	  iter = *list;
	  while { nr -= 1; nr + 1 > 0 }                                 // C 3737
	    { iter = g_list_next! (iter); }
	}
      else if ! val_in_menubar && ! iter_in_new_menubar                 // C 3739
	{
	  /*  This corresponds to:
	        Current:  A B C
	        New:      A X C
	      Rename B to X.  This might seem to be a strange thing to do,
	      since if there is a menu under B it will be totally wrong for X.
	      But consider editing a C file.  Then there is a C-mode menu
	      (corresponds to B above).
	      If then doing C-x C-f the minibuf menu (X above) replaces the
	      C-mode menu.  When returning from the minibuffer, we get
	      back the C-mode menu.  Thus we do:
	        Rename B to X (C-mode to minibuf menu)
	        Rename X to B (minibuf to C-mode menu).
	      If the X menu hasn't been invoked, the menu under B
	      is up to date when leaving the minibuffer.  */            // C 3741-3754
	  let wlabel: *mut GtkLabel = GTK_LABEL! (XG_BIN_CHILD! (witem));   // C 3755
	  let utf8_label: *mut c_char = get_utf8_string ((*val).name);  // C 3756

	  /* GTK menu items don't notice when their labels have been
	     changed from underneath them, so we have to explicitly
	     use g_object_notify to tell listeners (e.g., a GMenuModel
	     bridge that might be loaded) that the item's label has
	     changed.  */                                              // C 3758-3762
	  gtk_label_set_text (wlabel, utf8_label);                      // C 3763
	  g_object_notify (G_OBJECT! (witem), c"label".as_ptr ());      // C 3764
	  if ! utf8_label.is_null ()
	    { g_free (utf8_label as gpointer); }                        // C 3765
	  iter = g_list_next! (iter);                                   // C 3766
	  val = (*val).next;                                            // C 3767
	  pos += 1;                                                     // C 3768
	}
      else if ! val_in_menubar && iter_in_new_menubar                   // C 3770
	{
	  /*  This corresponds to:
	        Current:  A B C
	        New:      A X B C
	      Insert X.  */                                             // C 3772-3775

	  let mut nr: c_int = pos;                                      // C 3777
	  let mut group: *mut GSList = std::ptr::null_mut ();           // C 3778
	  let w: *mut GtkWidget
	    = xg_create_one_menuitem (val,                              // C 3779
				      f,
				      select_cb,
				      highlight_cb,
				      cl_data,
				      (&raw mut group));                // C 3784

	  /* Create a possibly empty submenu for menu bar items, since some
	     themes don't highlight items correctly without it. */     // C 3786-3787
	  let submenu: *mut GtkWidget
	    = create_menus (std::ptr::null_mut (), f,                   // C 3788
			    select_cb, deactivate_cb,
			    highlight_cb,
			    false, false, std::ptr::null_mut (),
			    cl_data, std::ptr::null ());            // C 3791

	  gtk_widget_set_name (w, MENU_ITEM_NAME.as_ptr ());            // C 3793
	  gtk_menu_shell_insert (GTK_MENU_SHELL! (menubar), w, pos);    // C 3794
	  gtk_menu_item_set_submenu (GTK_MENU_ITEM! (w), submenu);      // C 3795

	  g_list_free (*list);                                          // C 3797
	  *list = gtk_container_get_children (GTK_CONTAINER! (menubar));   // C 3798
	  iter = *list;
	  while { nr -= 1; nr + 1 > 0 }                                 // C 3799
	    { iter = g_list_next! (iter); }
	  iter = g_list_next! (iter);                                   // C 3800
	  val = (*val).next;                                            // C 3801
	  pos += 1;                                                     // C 3802
	}
      else /* if (val_in_menubar && iter_in_new_menubar) */             // C 3804
	{
	  let mut nr: c_int = pos;                                      // C 3806
	  /*  This corresponds to:
	        Current:  A B C
	        New:      A C B
	      Move C before B  */                                       // C 3807-3810

	  g_object_ref (G_OBJECT! (witem2) as gpointer);                // C 3812
	  gtk_container_remove (GTK_CONTAINER! (menubar), GTK_WIDGET! (witem2));   // C 3813
	  gtk_menu_shell_insert (GTK_MENU_SHELL! (menubar),             // C 3814
				 GTK_WIDGET! (witem2), pos);            // C 3815
	  g_object_unref (G_OBJECT! (witem2) as gpointer);              // C 3816

	  g_list_free (*list);                                          // C 3818
	  *list = gtk_container_get_children (GTK_CONTAINER! (menubar));   // C 3819
	  iter = *list;
	  while { nr -= 1; nr + 1 > 0 }                                 // C 3820
	    { iter = g_list_next! (iter); }
	  if ! iter.is_null () { iter = g_list_next! (iter); }          // C 3821
	  val = (*val).next;                                            // C 3822
	  pos += 1;                                                     // C 3823
	}
    }

  /* Update the rest of the menu bar.  */                               // C 3827
  xg_update_menubar (menubar, f, list, iter, pos, val,                  // C 3828
		     select_cb, deactivate_cb, highlight_cb, cl_data);  // C 3829
}

/* C 3832-3835's comment above `xg_update_menu_item`, carried as C's own text.  */
/* C: /* Update the menu item W so it corresponds to VAL.
   C:    SELECT_CB is the callback to use when a menu item is selected.
   C:    HIGHLIGHT_CB is the callback to call when entering/leaving menu items.
   C:    CL_DATA is the data to set in the widget for menu invocation.  */  */

/// C 3837-3945: `static void xg_update_menu_item (widget_value *val, GtkWidget *w, GCallback
/// select_cb, GCallback highlight_cb, xg_menu_cb_data *cl_data)` - `static` and its address is
/// never taken, so a plain `unsafe fn`.  C 3845-3850's five pointer locals are the port's nulls
/// (`GtkLabel *wlbl = 0`, the two `const char *` and C 3852's `false`), C 3859's `GTK_IS_BOX` is
/// the mirror declaration this slice adds, C 3863-3864/3888-3889's `list->data`/
/// `list->next->data` reads are the `GList` members (`include/gtk.rs` 68-70),
/// C 3870/3873's `g_object_ref`/`g_object_unref` take C's `GObject *` through the port's
/// `gpointer`, C 3897-3898's `gtk_label_get_label` is slice 8's mirror entry point, C 3900/3906's
/// two comparisons are C's own `strcmp` tests with the port's null checks for C's `! old_key`/
/// `! old_label`, C 3915/3917's `gtk_widget_get_sensitive` is this slice's second mirror
/// declaration and its `gboolean` result is the port's `!= 0`/`== 0`, C 3920's
/// `g_object_get_data` result takes C's conversion, C 3931/3936's `select_id` tests are the
/// port's `== 0`/`!= 0` over a `gulong`, and C 3933-3934's `g_signal_connect` passes the
/// *variable* `select_cb` - so it stands in the `g_signal_connect!` macro's own
/// `g_signal_connect_data` expansion, as C 3359's and C 3469's do.
/// C: static void
/// C: xg_update_menu_item (widget_value *val,
/// C:                      GtkWidget *w,
/// C:                      GCallback select_cb,
/// C:                      GCallback highlight_cb,
/// C:                      xg_menu_cb_data *cl_data)
#[cfg (feature = "use_gtk")]
unsafe fn xg_update_menu_item (val: *mut widget_value, w: *mut GtkWidget, select_cb: GCallback,
			       highlight_cb: GCallback, cl_data: *mut xg_menu_cb_data)
{
  let wchild: *mut GtkWidget;                                           // C 3844
  let mut wlbl: *mut GtkLabel = std::ptr::null_mut ();                  // C 3845
  let mut wkey: *mut GtkLabel = std::ptr::null_mut ();                  // C 3846
  let utf8_label: *mut c_char;                                          // C 3847
  let utf8_key: *mut c_char;                                            // C 3848
  let mut old_label: *const c_char = std::ptr::null ();                 // C 3849
  let mut old_key: *const c_char = std::ptr::null ();                   // C 3850
  let cb_data: *mut xg_menu_item_cb_data;                               // C 3851
  let mut label_changed: bool = false;                                  // C 3852

  wchild = XG_BIN_CHILD! (w);                                           // C 3854
  utf8_label = get_utf8_string ((*val).name);                           // C 3855
  utf8_key = get_utf8_string ((*val).key);                              // C 3856

  /* See if W is a menu item with a key.  See make_menu_item above.  */  // C 3858
  if GTK_IS_BOX! (wchild)                                               // C 3859
    {
      let list: *mut GList = gtk_container_get_children (GTK_CONTAINER! (wchild));   // C 3861

      wlbl = GTK_LABEL! ((*list).data);                                 // C 3863
      wkey = GTK_LABEL! ((*(*list).next).data);                         // C 3864
      g_list_free (list);                                               // C 3865

      if utf8_key.is_null ()                                            // C 3867
	{
	  /* Remove the key and keep just the label.  */                // C 3869
	  g_object_ref (G_OBJECT! (wlbl) as gpointer);                  // C 3870
	  gtk_container_remove (GTK_CONTAINER! (w), wchild);            // C 3871
	  gtk_container_add (GTK_CONTAINER! (w), GTK_WIDGET! (wlbl));   // C 3872
	  g_object_unref (G_OBJECT! (wlbl) as gpointer);                // C 3873
	  wkey = std::ptr::null_mut ();                                 // C 3874
	}

    }
  else /* Just a label.  */                                             // C 3878
    {
      wlbl = GTK_LABEL! (wchild);                                       // C 3880

      /* Check if there is now a key.  */                               // C 3882
      if ! utf8_key.is_null ()                                          // C 3883
	{
	  let wtoadd: *mut GtkWidget
	    = make_widget_for_menu_item (utf8_label, utf8_key);         // C 3885
	  let list: *mut GList = gtk_container_get_children (GTK_CONTAINER! (wtoadd));   // C 3886

	  wlbl = GTK_LABEL! ((*list).data);                             // C 3888
	  wkey = GTK_LABEL! ((*(*list).next).data);                     // C 3889
	  g_list_free (list);                                           // C 3890

	  gtk_container_remove (GTK_CONTAINER! (w), wchild);            // C 3892
	  gtk_container_add (GTK_CONTAINER! (w), wtoadd);               // C 3893
	}
    }

  if ! wkey.is_null () { old_key = gtk_label_get_label (wkey); }        // C 3897
  if ! wlbl.is_null () { old_label = gtk_label_get_label (wlbl); }      // C 3898

  if ! wkey.is_null () && ! utf8_key.is_null ()                         // C 3900
      && (old_key.is_null () || strcmp (utf8_key, old_key) != 0)
    {
      label_changed = true;                                             // C 3902
      gtk_label_set_text (wkey, utf8_key);                              // C 3903
    }

  if ! utf8_label.is_null ()                                            // C 3906
      && (old_label.is_null () || strcmp (utf8_label, old_label) != 0)
    {
      label_changed = true;                                             // C 3908
      gtk_label_set_text (wlbl, utf8_label);                            // C 3909
    }

  if ! utf8_key.is_null () { g_free (utf8_key as gpointer); }           // C 3912
  if ! utf8_label.is_null () { g_free (utf8_label as gpointer); }       // C 3913

  if ! (*val).enabled && gtk_widget_get_sensitive (w) != 0              // C 3915
    { gtk_widget_set_sensitive (w, FALSE); }                            // C 3916
  else if (*val).enabled && gtk_widget_get_sensitive (w) == 0           // C 3917
    { gtk_widget_set_sensitive (w, TRUE); }                             // C 3918

  cb_data = g_object_get_data (G_OBJECT! (w), XG_ITEM_DATA)             // C 3920
    as *mut xg_menu_item_cb_data;
  if ! cb_data.is_null ()                                               // C 3921
    {
      (*cb_data).call_data = (*val).call_data;                          // C 3923
      (*cb_data).help = (*val).help;                                    // C 3924
      (*cb_data).cl_data = cl_data;                                     // C 3925

      /* We assume the callback functions don't change.  */             // C 3927
      if ! (*val).call_data.is_null () && (*val).contents.is_null ()    // C 3928
	{
	  /* This item shall have a select callback.  */                // C 3930
	  if (*cb_data).select_id == 0                                  // C 3931
	    {
	      (*cb_data).select_id                                      // C 3932
		= g_signal_connect_data (G_OBJECT! (w) as gpointer,
					 c"activate".as_ptr (), select_cb,
					 cb_data as gpointer, None,
					 0 as GConnectFlags);               // C 3933-3934
	    }
	}
      else if (*cb_data).select_id != 0                                 // C 3936
	{
	  g_signal_handler_disconnect (w as gpointer, (*cb_data).select_id);   // C 3938
	  (*cb_data).select_id = 0;                                     // C 3939
	}
    }

  if label_changed /* See comment in xg_update_menubar.  */             // C 3943
    { g_object_notify (G_OBJECT! (w), c"label".as_ptr ()); }             // C 3944
}

/* C 3947's comment above `xg_update_toggle_item`, carried as C's own text.  */
/* C: /* Update the toggle menu item W so it corresponds to VAL.  */  */

/// C 3949-3953: `static void xg_update_toggle_item (widget_value *val, GtkWidget *w)` -
/// `static`, address never taken, so a plain `unsafe fn`.  C 3952's `val->selected` is the
/// `widget_value` mirror's `bool` and enters the `gboolean` parameter as `as gboolean` (C's own
/// usual conversion, the `xg_create_widget` row's class), and `GTK_CHECK_MENU_ITEM` is the
/// unit's own C 220 macro.
/// C: static void
/// C: xg_update_toggle_item (widget_value *val, GtkWidget *w)
#[cfg (feature = "use_gtk")]
unsafe fn xg_update_toggle_item (val: *mut widget_value, w: *mut GtkWidget)
{
  gtk_check_menu_item_set_active (GTK_CHECK_MENU_ITEM! (w),
				  (*val).selected as gboolean);         // C 3952
}

/* C 3955's comment above `xg_update_radio_item`, carried as C's own text.  */
/* C: /* Update the radio menu item W so it corresponds to VAL.  */  */

/// C 3957-3961: `static void xg_update_radio_item (widget_value *val, GtkWidget *w)` - C's own
/// text is the toggle function above with the comment changed, which the port carries as it
/// stands (the two are separate definitions in C, so they are separate `unsafe fn`s here).
/// C: static void
/// C: xg_update_radio_item (widget_value *val, GtkWidget *w)
#[cfg (feature = "use_gtk")]
unsafe fn xg_update_radio_item (val: *mut widget_value, w: *mut GtkWidget)
{
  gtk_check_menu_item_set_active (GTK_CHECK_MENU_ITEM! (w),
				  (*val).selected as gboolean);         // C 3960
}

/* ----------------------------------------------------------------------------------------------
   The fourth type-check macro this slice's function asks.  GTK's `GTK_IS_RADIO_MENU_ITEM` cannot
   go into `include/gtk.rs`'s `GTK_IS_*` family the way its three siblings below just did: two
   units that `include!` that mirror already carry their own copy (`src/pgtkmenu.rs` 229-236 under
   `have_pgtk`, `src/xmenu.rs` 783-786 under `have_x_windows`), so a mirror item would read
   `E0428` in whichever of them has the feature on.  The body is `src/pgtkmenu.rs`'s, which is the
   family's own spelling, and the real `G_TYPE_CHECK_INSTANCE_TYPE` test stays owed.
   ---------------------------------------------------------------------------------------------- */
/// C: gtk/gtkcheckmenuitem.h: `#define GTK_IS_RADIO_MENU_ITEM(obj) (G_TYPE_CHECK_INSTANCE_TYPE
/// ((obj), GTK_TYPE_RADIO_MENU_ITEM))` - C 4005/4020's two tests in `xg_update_submenu`.
/// **UNVERIFIED** (no GTK tree on this machine).
#[cfg (feature = "use_gtk")]
macro_rules! GTK_IS_RADIO_MENU_ITEM {
  ($o:expr) => { (! ($o).is_null ()) };
}

/* C 3963-3973's comment above `xg_update_submenu`, carried as C's own text.  */
/* C: /* Update the sub menu SUBMENU and all its children so it corresponds to VAL.
   C:    SUBMENU may be NULL, in that case a new menu is created.
   C:    F is the frame the menu bar belongs to.
   C:    VAL describes the contents of the menu bar.
   C:    SELECT_CB is the callback to use when a menu item is selected.
   C:    DEACTIVATE_CB is the callback to use when a sub menu is not shown anymore.
   C:    HIGHLIGHT_CB is the callback to call when entering/leaving menu items.
   C:    CL_DATA is the call back data to use for any newly created items.

   C:    Returns the updated submenu widget, that is SUBMENU unless SUBMENU
   C:    was NULL.  */  */

/// C 3975-4094: `static GtkWidget *xg_update_submenu (GtkWidget *submenu, struct frame *f,
/// widget_value *val, GCallback select_cb, GCallback deactivate_cb, GCallback highlight_cb,
/// xg_menu_cb_data *cl_data)` - `static` and recursive (C 4050 calls itself), so a plain
/// `unsafe fn` whose own name is in scope.  C 3984-3988's five locals are the port's nulls
/// (`GList *list = 0`, `first_radio = 0`), C 3993's two-part initialiser and C 3995's two-part
/// update are written at their own lines around the port's `while` (PORTING.md 2.2), C 3997's
/// `GTK_WIDGET (iter->data)` is the mirror's cast over the `GList` member, C 4002-4006's radio
/// tracking is C's own two tests with the port's null checks, C 4008/4013/4020/4027's four
/// `GTK_IS_*` tests are the mirror's three plus the unit's `GTK_IS_RADIO_MENU_ITEM` above,
/// C 4029/4038's `GTK_MENU_ITEM`/`gtk_menu_item_get_submenu` are the mirror's, C 4032's
/// `BUTTON_TYPE_NONE` is the lwlib mirror's (as `BUTTON_TYPE_RADIO`/`BUTTON_TYPE_TOGGLE` are),
/// C 4042's `g_object_ref` takes C's `GObject *` through the port's `gpointer`, C 4043's
/// `gtk_menu_item_set_submenu (witem, NULL)` is the null pointer, and C 4068/4072-4073's
/// destroy pair is slice 8's `xg_destroy_widgets`.
/// C: static GtkWidget *
/// C: xg_update_submenu (GtkWidget *submenu,
/// C: 		   struct frame *f,
/// C: 		   widget_value *val,
/// C: 		   GCallback select_cb,
/// C: 		   GCallback deactivate_cb,
/// C: 		   GCallback highlight_cb,
/// C: 		   xg_menu_cb_data *cl_data)
#[cfg (feature = "use_gtk")]
unsafe fn xg_update_submenu (submenu: *mut GtkWidget, f: *mut frame, val: *mut widget_value,
			     select_cb: GCallback, deactivate_cb: GCallback,
			     highlight_cb: GCallback, cl_data: *mut xg_menu_cb_data)
  -> *mut GtkWidget
{
  let mut newsub: *mut GtkWidget = submenu;                             // C 3984
  let mut list: *mut GList = std::ptr::null_mut ();                     // C 3985
  let mut iter: *mut GList;                                             // C 3986
  let mut cur: *mut widget_value;                                       // C 3987
  let mut first_radio: *mut GList = std::ptr::null_mut ();              // C 3988

  if ! submenu.is_null ()                                               // C 3990
    { list = gtk_container_get_children (GTK_CONTAINER! (submenu)); }   // C 3991

  cur = val;                                                            // C 3993
  iter = list;                                                          // C 3993
  while ! cur.is_null () && ! iter.is_null ()                           // C 3994
    {
      let w: *mut GtkWidget = GTK_WIDGET! ((*iter).data);               // C 3997

      /* Remember first radio button in a group.  If we get a mismatch in
	 a radio group we must rebuild the whole group so that the connections
	 in GTK becomes correct.  */                                    // C 3999-4001
      if (*cur).button_type == BUTTON_TYPE_RADIO
	  && first_radio.is_null ()                                     // C 4002
	{ first_radio = iter; }                                         // C 4003
      else if (*cur).button_type != BUTTON_TYPE_RADIO                   // C 4004
	       && ! GTK_IS_RADIO_MENU_ITEM! (w)                         // C 4005
	{ first_radio = std::ptr::null_mut (); }                        // C 4006

      if GTK_IS_SEPARATOR_MENU_ITEM! (w)                               // C 4008
	{
	  if ! menu_separator_name_p ((*cur).name)                      // C 4010
	    { break; }                                                  // C 4011
	}
      else if GTK_IS_CHECK_MENU_ITEM! (w)                               // C 4013
	{
	  if (*cur).button_type != BUTTON_TYPE_TOGGLE                   // C 4015
	    { break; }                                                  // C 4016
	  xg_update_toggle_item (cur, w);                               // C 4017
	  xg_update_menu_item (cur, w, select_cb, highlight_cb, cl_data);   // C 4018
	}
      else if GTK_IS_RADIO_MENU_ITEM! (w)                               // C 4020
	{
	  if (*cur).button_type != BUTTON_TYPE_RADIO                    // C 4022
	    { break; }                                                  // C 4023
	  xg_update_radio_item (cur, w);                                // C 4024
	  xg_update_menu_item (cur, w, select_cb, highlight_cb, cl_data);   // C 4025
	}
      else if GTK_IS_MENU_ITEM! (w)                                     // C 4027
	{
	  let witem: *mut GtkMenuItem = GTK_MENU_ITEM! (w);              // C 4029
	  let sub: *mut GtkWidget;                                      // C 4030

	  if (*cur).button_type != BUTTON_TYPE_NONE                     // C 4032
	      || menu_separator_name_p ((*cur).name)                    // C 4033
	    { break; }                                                  // C 4034

	  xg_update_menu_item (cur, w, select_cb, highlight_cb, cl_data);   // C 4036

	  sub = gtk_menu_item_get_submenu (witem);                      // C 4038
	  if ! sub.is_null () && (*cur).contents.is_null ()             // C 4039
	    {
	      /* Not a submenu anymore.  */                             // C 4041
	      g_object_ref (G_OBJECT! (sub) as gpointer);               // C 4042
	      gtk_menu_item_set_submenu (witem, std::ptr::null_mut ());  // C 4043
	      gtk_widget_destroy (sub);                                 // C 4044
	    }
	  else if ! (*cur).contents.is_null ()                          // C 4046
	    {
	      let nsub: *mut GtkWidget;                                 // C 4048

	      nsub = xg_update_submenu (sub, f, (*cur).contents,        // C 4050
					select_cb, deactivate_cb,
					highlight_cb, cl_data);         // C 4052

	      /* If this item just became a submenu, we must set it.  */   // C 4054
	      if nsub != sub                                             // C 4055
		{ gtk_menu_item_set_submenu (witem, nsub); }            // C 4056
	    }
	}
      else
	{
	  /* Structural difference.  Remove everything from here and down
	     in SUBMENU.  */                                            // C 4061-4062
	  break;                                                        // C 4063
	}

      iter = g_list_next! (iter);                                       // C 3995 (the `for` step)
      cur = (*cur).next;                                                // C 3995 (the `for` step)
    }

  /* Remove widgets from first structural change.  */                   // C 4067
  if ! iter.is_null ()                                                  // C 4068
    {
      /* If we are adding new menu items below, we must remove from
	 first radio button so that radio groups become correct.  */    // C 4070-4071
      if ! cur.is_null () && ! first_radio.is_null ()                   // C 4072
	{ xg_destroy_widgets (first_radio); }
      else { xg_destroy_widgets (iter); }                               // C 4073
    }

  if ! cur.is_null ()                                                   // C 4076
    {
      /* More items added.  Create them.  */                            // C 4078
      newsub = create_menus (cur,                                       // C 4079
			     f,
			     select_cb,
			     deactivate_cb,
			     highlight_cb,
			     false,                                     // C 4084
			     false,                                     // C 4085
			     submenu,                                   // C 4086
			     cl_data,
			     std::ptr::null ());                        // C 4088
    }

  if ! list.is_null () { g_list_free (list); }                          // C 4091

  newsub                                                                // C 4093
}

/* C 4096-4104's comment above `xg_modify_menubar_widgets`, carried as C's own text.  */
/* C: /* Update the MENUBAR.
   C:    F is the frame the menu bar belongs to.
   C:    VAL describes the contents of the menu bar.
   C:    If DEEP_P, rebuild all but the top level menu names in
   C:    the MENUBAR.  If DEEP_P is zero, just rebuild the names in the menubar.
   C:    SELECT_CB is the callback to use when a menu item is selected.
   C:    DEACTIVATE_CB is the callback to use when a sub menu is not shown anymore.
   C:    HIGHLIGHT_CB is the callback to call when entering/leaving menu items.  */  */

/// C 4105-4170: `void xg_modify_menubar_widgets (GtkWidget *menubar, struct frame *f,
/// widget_value *val, bool deep_p, GCallback select_cb, GCallback deactivate_cb, GCallback
/// highlight_cb)` - non-`static` (gtkutil.h 104 declares it and `xmenu.c` calls it), so
/// `#[unsafe(no_mangle)]` with the C ABI.  C 4112's `list` is the mirror's
/// `gtk_container_get_children` result and is written by the call below, hence the port's `mut`
/// and its `&raw mut` at C 4118; C 4116's `g_object_get_data` result takes C's conversion;
/// C 4132/4140's two `for` heads are the port's `while` with C's step at the loop's end
/// (PORTING.md 2.2); C 4135/4137's two `= 0` locals are the null pointer and the null
/// `GtkMenuItem *`; C 4142's `GTK_MENU_ITEM (iter->data)` is the mirror's cast over `GList`'s
/// member; C 4143's label test is slice 8's `xg_item_label_same_p`; C 4145's
/// `gtk_menu_item_get_submenu` and C 4150's recursive `xg_update_submenu` are slice 11's; and
/// C 4160's `witem != 0` is the port's null check.
/// C: void
/// C: xg_modify_menubar_widgets (GtkWidget *menubar, struct frame *f,
/// C: 			   widget_value *val, bool deep_p,
/// C:                            GCallback select_cb, GCallback deactivate_cb,
/// C: 			   GCallback highlight_cb)
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_modify_menubar_widgets (menubar: *mut GtkWidget, f: *mut frame,
						    val: *mut widget_value, deep_p: bool,
						    select_cb: GCallback,
						    deactivate_cb: GCallback,
						    highlight_cb: GCallback)
{
  let cl_data: *mut xg_menu_cb_data;                                    // C 4111
  let mut list: *mut GList = gtk_container_get_children (GTK_CONTAINER! (menubar));   // C 4112

  if list.is_null () { return; }                                        // C 4114

  cl_data = g_object_get_data (G_OBJECT! (menubar), XG_FRAME_DATA)      // C 4116
    as *mut xg_menu_cb_data;

  xg_update_menubar (menubar, f, (&raw mut list), list, 0, (*val).contents,   // C 4118
		     select_cb, deactivate_cb, highlight_cb, cl_data);    // C 4119

  if deep_p                                                             // C 4121
    {
      let mut cur: *mut widget_value;                                   // C 4123

      /* Update all sub menus.
	 We must keep the submenus (GTK menu item widgets) since the
	 X Window in the XEvent that activates the menu are those widgets.  */   // C 4125-4127

      /* Update cl_data, menu_item things in F may have changed.  */     // C 4129
      update_cl_data (cl_data, f, highlight_cb);                        // C 4130

      cur = (*val).contents;                                            // C 4132
      while ! cur.is_null ()                                            // C 4132
	{
	  let mut iter: *mut GList;                                      // C 4134
	  let mut sub: *mut GtkWidget = std::ptr::null_mut ();           // C 4135
	  let newsub: *mut GtkWidget;                                    // C 4136
	  let mut witem: *mut GtkMenuItem = std::ptr::null_mut ();       // C 4137

	  /* Find sub menu that corresponds to val and update it.  */    // C 4139
	  iter = list;                                                   // C 4140
	  while ! iter.is_null ()                                        // C 4140
	    {
	      witem = GTK_MENU_ITEM! ((*iter).data);                     // C 4142
	      if xg_item_label_same_p (witem, (*cur).name)               // C 4143
		{
		  sub = gtk_menu_item_get_submenu (witem);               // C 4145
		  break;                                                 // C 4146
		}
	      iter = g_list_next! (iter);                                // C 4140 (the `for` step)
	    }

	  newsub = xg_update_submenu (sub,                               // C 4150
				      f,
				      (*cur).contents,
				      select_cb,
				      deactivate_cb,
				      highlight_cb,
				      cl_data);                          // C 4156
	  /* sub may still be NULL.  If we just updated non deep and added
	     a new menu bar item, it has no sub menu yet.  So we set the
	     newly created sub menu under witem.  */                     // C 4157-4159
	  if newsub != sub && ! witem.is_null ()                         // C 4160
	    {
	      xg_set_screen (newsub, f);                                 // C 4162
	      gtk_menu_item_set_submenu (witem, newsub);                 // C 4163
	    }
	  cur = (*cur).next;                                             // C 4132 (the `for` step)
	}
    }

  g_list_free (list);                                                   // C 4168
  gtk_widget_show_all (menubar);                                        // C 4169
}


/* C 4172-4174's comment above `menubar_map_cb`, carried as C's own text.  */
/* C: /* Callback called when the menu bar W is mapped.
   C:    Used to find the height of the menu bar if we didn't get it
   C:    after showing the widget.  */  */

/// C 4176-4188: `static void menubar_map_cb (GtkWidget *w, gpointer user_data)` - `static` in C,
/// but C 4212 (the next slice) takes its address for `g_signal_connect`, so the port defines it
/// `unsafe extern "C" fn`.  C 4179's uninitialised `GtkRequisition req` is the port's zeroed
/// value (PORTING.md 1.5, the C 2410 shape), C 4180's `struct frame *f = user_data` is C's
/// implicit conversion, C 4181's `NULL` is the null pointer and its `&req` the `&raw mut` form,
/// C 4182's `xg_get_scale` is this file's own (C 281), C 4183/4185's `FRAME_MENUBAR_HEIGHT`
/// is `include/xterm.rs` 1179-1198's macro - whose live arm this slice added, so the read and the
/// write are the same place expression C's are.
/// C: static void
/// C: menubar_map_cb (GtkWidget *w, gpointer user_data)
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn menubar_map_cb (w: *mut GtkWidget, user_data: gpointer)
{
  let mut req: GtkRequisition = GtkRequisition { width: 0, height: 0 };   // C 4179
  let f: *mut frame = user_data as *mut frame;                          // C 4180
  gtk_widget_get_preferred_size (w, std::ptr::null_mut (), (&raw mut req));   // C 4181
  req.height *= xg_get_scale (f);                                       // C 4182
  if FRAME_MENUBAR_HEIGHT! (f) != req.height                            // C 4183
    {
      FRAME_MENUBAR_HEIGHT! (f) = req.height;                           // C 4185
      /* C 4186's fifth argument is the `bool pretend` parameter, so C's `0` is the port's `false`.  */
      adjust_frame_size (f, -1, -1, 2, false, Qmenu_bar_lines ());       // C 4186
    }
}

/* ----------------------------------------------------------------------------------------------
   `gtk_widget_get_mapped` cannot go into `include/gtk.rs`: three units that `include!` that mirror
   already carry their own copy (`src/xmenu.rs` 794, `src/pgtkmenu.rs` 243, `src/xterm.rs` 31215),
   so a mirror item would read `E0428` in each of them.  It stands in this unit, the shape Owed 10
   and Owed 12 record for the same class.
   ---------------------------------------------------------------------------------------------- */
/// C: gtk/gtkwidget.h: `gboolean gtk_widget_get_mapped (GtkWidget *widget);` - C 4200's first
/// test and C 4333's per-child test in `xg_event_is_for_menubar`.  **UNVERIFIED**.
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  pub fn gtk_widget_get_mapped (widget: *mut GtkWidget) -> gboolean;
}

/* C 4190-4191's comment above `xg_update_frame_menubar`, carried as C's own text.  */
/* C: /* Recompute all the widgets of frame F, when the menu bar has been
   C:    changed.  */  */

/// C 4193-4234: `void xg_update_frame_menubar (struct frame *f)` - non-`static` (gtkutil.h 112
/// declares it and `xdisp.c` calls it), so `#[unsafe(no_mangle)]` with the C ABI.  C 4196's
/// `f->output_data.xp` is C 35/38's `#define xp`, which Rust cannot spell inside an expression,
/// so the port writes the member C's own `#define` selects as a `#[cfg]` pair (the file's header
/// note at 108-112) - this function stands in **both** arms, unlike the slice-1/2 bodies that are
/// arm-gated already.  C 4197's uninitialised `GtkRequisition req` is the port's zeroed value
/// (PORTING.md 1.5), C 4200/4203/4204's pointer tests are the port's null checks with
/// C 4201/4204's two `return`s, C 4208-4210's pack and reorder are the mirror's entries,
/// C 4212's `g_signal_connect` takes `menubar_map_cb`'s address through the mirror's macro,
/// C 4217's `#if !defined HAVE_PGTK && defined HAVE_GTK3` is that gate pair, and C 4231's `0` is
/// the `bool pretend` parameter of `adjust_frame_size` (the C 4186 class), written `false`.
/// C: void
/// C: xg_update_frame_menubar (struct frame *f)
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_update_frame_menubar (f: *mut frame)
{
  /* C 4196's `f->output_data.xp`: the `#[cfg]` pair is C 35/38's `#define xp`.  */
  #[cfg (not (feature = "have_pgtk"))]
  let x: *mut xp_output = (*f).output_data.x as *mut xp_output;         // C 4196 (`xp` = `x`)
  #[cfg (feature = "have_pgtk")]
  let x: *mut xp_output = (*f).output_data.pgtk as *mut xp_output;      // C 4196 (`xp` = `pgtk`)
  let mut req: GtkRequisition = GtkRequisition { width: 0, height: 0 };   // C 4197
  let scale: c_int = xg_get_scale (f);                                  // C 4198

  if (*x).menubar_widget.is_null ()                                     // C 4200
      || gtk_widget_get_mapped ((*x).menubar_widget) != 0
    { return; }                                                         // C 4201

  if ! (*x).menubar_widget.is_null ()                                   // C 4203
      && ! gtk_widget_get_parent ((*x).menubar_widget).is_null ()
    { return; } /* Already done this, happens for frames created invisible.  */   // C 4204

  block_input ();                                                       // C 4206

  gtk_box_pack_start (GTK_BOX! ((*x).vbox_widget), (*x).menubar_widget,   // C 4208
		     FALSE, FALSE, 0);                                  // C 4209
  gtk_box_reorder_child (GTK_BOX! ((*x).vbox_widget),
			 (*x).menubar_widget, 0);                       // C 4210

  g_signal_connect! ((*x).menubar_widget, c"map".as_ptr (),             // C 4212
		     menubar_map_cb, f as gpointer);
  gtk_widget_show_all ((*x).menubar_widget);                            // C 4213
  gtk_widget_get_preferred_size ((*x).menubar_widget,
				 std::ptr::null_mut (), (&raw mut req));   // C 4214
  req.height *= scale;                                                  // C 4215

  /* C 4217's `#if !defined HAVE_PGTK && defined HAVE_GTK3`.  */
  #[cfg (all (not (feature = "have_pgtk"), feature = "have_gtk3"))]
  {
    if (*FRAME_DISPLAY_INFO! (f)).n_planes == 32                        // C 4218
      {
	let screen: *mut GdkScreen
	  = gtk_widget_get_screen ((*x).menubar_widget);                // C 4220
	let visual: *mut GdkVisual = gdk_screen_get_system_visual (screen);   // C 4221

	gtk_widget_realize ((*x).menubar_widget);                       // C 4223
	gtk_widget_set_visual ((*x).menubar_widget, visual);            // C 4224
      }
  }

  if FRAME_MENUBAR_HEIGHT! (f) != req.height                            // C 4228
    {
      FRAME_MENUBAR_HEIGHT! (f) = req.height;                           // C 4230
      adjust_frame_size (f, -1, -1, 2, false, Qmenu_bar_lines ());      // C 4231
    }
  unblock_input ();                                                     // C 4233
}

/* C 4236-4237's comment above `free_frame_menubar`, carried as C's own text.  */
/* C: /* Get rid of the menu bar of frame F, and free its storage.
   C:    This is used when deleting a frame, and when turning off the menu bar.  */  */

/// C 4239-4256: `void free_frame_menubar (struct frame *f)` - non-`static` (gtkutil.h 110
/// declares it and `frame.c` calls it), so `#[unsafe(no_mangle)]` with the C ABI.  Its own
/// `f->output_data.xp` is the same `#[cfg]` pair as above, C 4244's test is the port's null
/// check, C 4248's `gtk_container_remove` and C 4251's `= 0` are the mirror entry point and the
/// null pointer, and C 4253's `0` is again `adjust_frame_size`'s `bool pretend` parameter.
/// C: void
/// C: free_frame_menubar (struct frame *f)
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn free_frame_menubar (f: *mut frame)
{
  /* C 4242's `f->output_data.xp`: the `#[cfg]` pair is C 35/38's `#define xp`.  */
  #[cfg (not (feature = "have_pgtk"))]
  let x: *mut xp_output = (*f).output_data.x as *mut xp_output;         // C 4242 (`xp` = `x`)
  #[cfg (feature = "have_pgtk")]
  let x: *mut xp_output = (*f).output_data.pgtk as *mut xp_output;      // C 4242 (`xp` = `pgtk`)

  if ! (*x).menubar_widget.is_null ()                                   // C 4244
    {
      block_input ();                                                   // C 4246

      gtk_container_remove (GTK_CONTAINER! ((*x).vbox_widget),
			    (*x).menubar_widget);                       // C 4248
      /* The menubar and its children shall be deleted when removed from
	 the container.  */                                            // C 4249-4250
      (*x).menubar_widget = std::ptr::null_mut ();                      // C 4251
      FRAME_MENUBAR_HEIGHT! (f) = 0;                                    // C 4252
      adjust_frame_size (f, -1, -1, 2, false, Qmenu_bar_lines ());      // C 4253
      unblock_input ();                                                 // C 4254
    }
}

/* ----------------------------------------------------------------------------------------------
   The X11 and GTK names `xg_event_is_for_menubar` needs and no mirror this unit reaches carries.

   `GenericEvent` is Xlib's event-type constant (`X11/X.h` 223) and `src/xwidget.rs` 2808 already
   declares it in-unit; `XButtonEvent` and `XGenericEventCookie` are Xlib records the port's
   `XEvent` stand-in has no members for (`include/xlib.rs` 1556 is a 192-byte placeholder - the
   `src/xterm.rs` 23225-23228 note), so the port declares them at the use site and reads C's member
   text through a local cast (`src/xmenu.rs` 212's shape, which is the same record's other
   consumer).  `XIDeviceEvent` is XInput2's, and **`X11/extensions/XInput2.h` is not on this
   machine**, so its member list is `src/xmenu.rs` 730-750's (the sibling's in-unit copy) and it is
   **UNVERIFIED** - no offset assertion is written for it.  `gtk_widget_intersect` cannot go into
   `include/gtk.rs` because `src/xterm.rs` 31215's neighbourhood already copies it.
   ---------------------------------------------------------------------------------------------- */
/// C: X11/X.h 223: `#define GenericEvent 35` - C 4275/4294/4313's test (the same constant
/// `src/xwidget.rs` 2808 carries).
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GenericEvent: c_int = 35;                 // X.h 223

/// C: Xlib.h 585: `typedef struct { int type; unsigned long serial; Bool send_event; Display
/// *display; Window window; Window root; Window subwindow; Time time; int x, y; int x_root,
/// y_root; unsigned int state; unsigned int button; Bool same_screen; } XButtonEvent;` - the
/// record C 4285-4289/4298/4321-4322 read through `event->xbutton`.  **Measured on this
/// machine's `/opt/homebrew/include/X11/Xlib.h`**: size 96, and `src/xmenu.rs` 296-302 asserts
/// the same head offsets for its own copy.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct XButtonEvent
{
  pub r#type: c_int,               // Xlib.h: `int type;`
  pub serial: c_ulong,             // Xlib.h: `unsigned long serial;`
  pub send_event: Bool,            // Xlib.h: `Bool send_event;`
  pub display: *mut Display,       // Xlib.h: `Display *display;`
  pub window: Window,              // Xlib.h: `Window window;`
  pub root: Window,                // Xlib.h: `Window root;`
  pub subwindow: Window,           // Xlib.h: `Window subwindow;`
  pub time: Time,                  // Xlib.h: `Time time;`
  pub x: c_int,                    // Xlib.h: `int x, y;`
  pub y: c_int,
  pub x_root: c_int,               // Xlib.h: `int x_root, y_root;`
  pub y_root: c_int,
  pub state: c_uint,               // Xlib.h: `unsigned int state;`
  pub button: c_uint,              // Xlib.h: `unsigned int button;`
  pub same_screen: Bool,           // Xlib.h: `Bool same_screen;`
}
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::size_of::<XButtonEvent> () == 96);
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::offset_of! (XButtonEvent, window) == 32);
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::offset_of! (XButtonEvent, x) == 64);
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::offset_of! (XButtonEvent, y) == 68);
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::offset_of! (XButtonEvent, same_screen) == 88);

/// C: Xlib.h 963: `typedef struct { int type; unsigned long serial; Bool send_event; Display
/// *display; int extension; int evtype; unsigned int cookie; void *data; } XGenericEventCookie;`
/// - the record C 4274 reads `data` from.  **Measured on this machine**: size 56, `evtype`@36,
/// `data`@48 - the two offsets `src/xwidget.rs` 2969-2973 asserts for its own copy.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct XGenericEventCookie
{
  pub r#type: c_int,               // Xlib.h: `int type;`
  pub serial: c_ulong,             // Xlib.h: `unsigned long serial;`
  pub send_event: Bool,            // Xlib.h: `Bool send_event;`
  pub display: *mut Display,       // Xlib.h: `Display *display;`
  pub extension: c_int,            // Xlib.h: `int extension;`
  pub evtype: c_int,               // Xlib.h: `int evtype;`
  pub cookie: c_uint,              // Xlib.h: `unsigned int cookie;`
  pub data: *mut c_void,           // Xlib.h: `void *data;`
}
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::size_of::<XGenericEventCookie> () == 56);
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::offset_of! (XGenericEventCookie, evtype) == 36);
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::offset_of! (XGenericEventCookie, data) == 48);

/// C: X11/extensions/XInput2.h (libXi): the `XIDeviceEvent` record C 4274's cast names and
/// C 4277-4280/4295/4315-4316 read (`event_x`, `event_y`, `event`).  **XInput2.h is not on this
/// machine**, so this member list is `src/xmenu.rs` 730-750's in-unit copy (the same header's
/// other consumer) and is **UNVERIFIED**: no offset assertion is written for it.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk"), feature = "have_xinput2"))]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct XIDeviceEvent
{
  pub r#type: c_int,               // XInput2.h: `int type;`
  pub serial: c_ulong,             // XInput2.h: `unsigned long serial;`
  pub send_event: Bool,            // XInput2.h: `Bool send_event;`
  pub display: *mut Display,       // XInput2.h: `Display *display;`
  pub extension: c_int,            // XInput2.h: `int extension;`
  pub evtype: c_int,               // XInput2.h: `int evtype;`
  pub deviceid: c_int,             // XInput2.h: `int deviceid;`
  pub sourceid: c_int,             // XInput2.h: `int sourceid;`
  pub detail: c_int,               // XInput2.h: `int detail;`
  pub flags: c_int,                // XInput2.h: `int flags;`
  pub root: Window,                // XInput2.h: `Window root;`
  pub event: Window,               // XInput2.h: `Window event;`
  pub child: Window,               // XInput2.h: `Window child;`
  pub root_x: f64,                 // XInput2.h: `double root_x;`
  pub root_y: f64,                 // XInput2.h: `double root_y;`
  pub event_x: f64,                // XInput2.h: `double event_x;`
  pub event_y: f64,                // XInput2.h: `double event_y;`
  pub time: Time,                  // XInput2.h: `Time time;`
  /* C 6703/6704 read `xev->group.effective` and `xev->mods.effective`, so the two state records
     that close XInput2's `XIDeviceEvent` are appended here, in that header's declared tail order
     (`buttons`, `valuators`, `mods`, `group`).  `src/xfns.rs` 13230-13272 carries the same four
     without `group`, and `src/xmenu.rs` 730-750's copy stops at `time`.  **No header on this
     machine can measure them**, so no offset assertion is written (the doc comment above says the
     same) and the round that lands `X11/extensions/XInput2.h` settles all three copies at once;
     this file's copy also keeps `time` where the earlier slice put it.  */
  pub buttons: XIButtonState,      // XInput2.h: `XIButtonState buttons;`
  pub valuators: XIValuatorState,  // XInput2.h: `XIValuatorState valuators;`
  pub mods: XIModifierState,       // XInput2.h: `XIModifierState mods;` (C 6704)
  pub group: XIGroupState,         // XInput2.h: `XIGroupState group;` (C 6703)
}
/// C: X11/extensions/XInput2.h: `typedef struct { int mask_len; unsigned char *mask; }
/// XIButtonState;` - the member before `valuators`, carried so the tail above keeps that header's
/// order (`src/xfns.rs` 13210-13215's shape).  **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk"), feature = "have_xinput2"))]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct XIButtonState
{
  pub mask_len: c_int,             // XInput2.h: `int mask_len;`
  pub mask: *mut c_uchar,          // XInput2.h: `unsigned char *mask;`
}
/// C: X11/extensions/XInput2.h: `typedef struct { int num_valuators; int *valuators; double *values;
/// } XIValuatorState;` - the next member, carried for the same reason.  **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk"), feature = "have_xinput2"))]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct XIValuatorState
{
  pub num_valuators: c_int,        // XInput2.h: `int num_valuators;`
  pub valuators: *mut c_int,       // XInput2.h: `int *valuators;`
  pub values: *mut f64,            // XInput2.h: `double *values;`
}
/// C: X11/extensions/XInput2.h: `typedef struct { int base; int latched; int locked; int effective;
/// } XIModifierState;` - the type of C 6704's read (`src/xfns.rs` 13233-13242's measured-in-shape
/// twin).  **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk"), feature = "have_xinput2"))]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct XIModifierState
{
  pub base: c_int,                 // XInput2.h: `int base;`
  pub latched: c_int,              // XInput2.h: `int latched;`
  pub locked: c_int,               // XInput2.h: `int locked;`
  pub effective: c_int,            // XInput2.h: `int effective;` (C 6704)
}
/// C: X11/extensions/XInput2.h: `typedef struct { int base; int latched; int locked; int effective;
/// } XIGroupState;` - the type of C 6703's read.  **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk"), feature = "have_xinput2"))]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct XIGroupState
{
  pub base: c_int,                 // XInput2.h: `int base;`
  pub latched: c_int,              // XInput2.h: `int latched;`
  pub locked: c_int,               // XInput2.h: `int locked;`
  pub effective: c_int,            // XInput2.h: `int effective;` (C 6703)
}

/// C: gtk/gtkwidget.h: `gboolean gtk_widget_intersect (GtkWidget *widget, const GdkRectangle
/// *area, GdkRectangle *intersection);` - C 4333's per-child test.  Carried in-unit because
/// `src/xterm.rs` 31215's neighbourhood already copies it (Owed 10/12's class); **UNVERIFIED**.
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  pub fn gtk_widget_intersect (widget: *mut GtkWidget, area: *const GdkRectangle,
			       intersection: *mut GdkRectangle) -> gboolean;
}

/* C 4258's `#ifndef HAVE_PGTK` (its `#endif` is C 4339).  */

/// C 4259-4338: `bool xg_event_is_for_menubar (struct frame *f, const XEvent *event)` -
/// non-`static` (gtkutil.h 114 declares it and `xterm.c` calls it), so `#[unsafe(no_mangle)]`
/// with the C ABI, and the whole body stands under C 4258's `#ifndef HAVE_PGTK`.  C 4262's
/// `f->output_data.x` is the plain member (the function is already X11-only, so no `#[cfg]` pair
/// is needed here), C 4267's `GdkEvent gevent` is the mirror union, C 4268's `GtkWidget *gwdesc`
/// and C 4264/4265's two locals are the port's declarations, and the four `XEvent` member
/// families C reads are spelled through the in-unit records above (the `src/xmenu.rs` 212 shape):
/// `event->type` and `event->xcookie.data` through `XGenericEventCookie`, `event->xbutton.*`
/// through `XButtonEvent` - **XInput2's `xev->` reads keep C's text**, because that header is not
/// on this machine and the record is UNVERIFIED.  C 4313-4325's `#ifdef HAVE_XINPUT2` / `#else`
/// pair around the two `rec.x`/`rec.y` stores is the `xi2_p`-style `let` pair the file already
/// uses (C 1546-1548's shape), C 4315-4316's double-to-`int` stores take C's own conversion
/// (`as c_int`), C 4321-4322's are integer divisions of `c_int`s, and C 4330's `for` head is the
/// port's `while` with C's step at the end.
/// C: bool
/// C: xg_event_is_for_menubar (struct frame *f, const XEvent *event)
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_event_is_for_menubar (f: *mut frame, event: *const XEvent) -> bool
{
  let x: *mut x_output = (*f).output_data.x as *mut x_output;           // C 4262
  let mut iter: *mut GList;                                             // C 4263
  let mut rec: GdkRectangle = GdkRectangle { x: 0, y: 0, width: 0, height: 0 };   // C 4264
  let mut list: *mut GList;                                             // C 4265
  let gdpy: *mut GdkDisplay;                                            // C 4266
  let gw: *mut GdkWindow;                                               // C 4267
  let mut gevent: GdkEvent = core::mem::zeroed ();                     // C 4268
  let gwdesc: *mut GtkWidget;                                           // C 4269

  if (*x).menubar_widget.is_null () { return false; }                   // C 4271

  /* C 4273's `#ifdef HAVE_XINPUT2` opens here; its `else` is C 4283.  */
  #[cfg (feature = "have_xinput2")]
  let xev: *mut XIDeviceEvent
    = (*(event as *const XGenericEventCookie)).data as *mut XIDeviceEvent;   // C 4274

  #[cfg (feature = "have_xinput2")]
  { if (*(event as *const XGenericEventCookie)).r#type == GenericEvent   // C 4275
      {
	/* XI_ButtonPress or XI_ButtonRelease or a touch event.  */
	if ! ((*xev).event_x >= 0.0                                     // C 4277
	      && (*xev).event_x < FRAME_PIXEL_WIDTH (f) as f64         // C 4278
	      && (*xev).event_y >= 0.0                                  // C 4279
	      && (*xev).event_y < FRAME_MENUBAR_HEIGHT! (f) as f64)     // C 4280
	  { return false; }                                             // C 4281
      }
    }

  #[cfg (not (feature = "have_xinput2"))]
  { if ! ((*(event as *const XButtonEvent)).x >= 0                      // C 4285
	  && (*(event as *const XButtonEvent)).x < FRAME_PIXEL_WIDTH (f)   // C 4286
	  && (*(event as *const XButtonEvent)).y >= 0                   // C 4287
	  && (*(event as *const XButtonEvent)).y < FRAME_MENUBAR_HEIGHT! (f)   // C 4288
	  && (*(event as *const XButtonEvent)).same_screen != 0)        // C 4289
      { return false; }                                                 // C 4290
  }
  #[cfg (feature = "have_xinput2")]
  { if (*(event as *const XGenericEventCookie)).r#type != GenericEvent   // C 4275's test, inverted
      {
	if ! ((*(event as *const XButtonEvent)).x >= 0                  // C 4285
	      && (*(event as *const XButtonEvent)).x < FRAME_PIXEL_WIDTH (f)   // C 4286
	      && (*(event as *const XButtonEvent)).y >= 0               // C 4287
	      && (*(event as *const XButtonEvent)).y < FRAME_MENUBAR_HEIGHT! (f)   // C 4288
	      && (*(event as *const XButtonEvent)).same_screen != 0)    // C 4289
	  { return false; }                                             // C 4290
      }
  }

  gdpy = gdk_x11_lookup_xdisplay (FRAME_X_DISPLAY! (f));                // C 4292
  /* C 4293's `#ifdef HAVE_XINPUT2` opens here; its `else` is C 4296.  */
  #[cfg (feature = "have_xinput2")]
  { if (*(event as *const XGenericEventCookie)).r#type == GenericEvent   // C 4294
      { gw = gdk_x11_window_lookup_for_display (gdpy, (*xev).event) as *mut GdkWindow; }  // C 4295
    else
      { gw = gdk_x11_window_lookup_for_display (gdpy,
						(*(event as *const XButtonEvent)).window) as *mut GdkWindow; }   // C 4298
  }
  #[cfg (not (feature = "have_xinput2"))]
  { gw = gdk_x11_window_lookup_for_display (gdpy,
					    (*(event as *const XButtonEvent)).window) as *mut GdkWindow; }   // C 4298
  if gw.is_null () { return false; }                                    // C 4299
  gevent.any.window = gw;                                               // C 4300
  gevent.any.r#type = GDK_NOTHING;                                      // C 4301
  gwdesc = gtk_get_event_widget ((&raw mut gevent));                    // C 4302
  if gwdesc.is_null () { return false; }                                // C 4303
  if ! GTK_IS_MENU_BAR! (gwdesc)                                        // C 4304
      && ! GTK_IS_MENU_ITEM! (gwdesc)                                   // C 4305
      && gtk_widget_is_ancestor ((*x).menubar_widget, gwdesc) == 0    // C 4306
    { return false; }                                                   // C 4307

  list = gtk_container_get_children (GTK_CONTAINER! ((*x).menubar_widget));   // C 4309
  if list.is_null () { return false; }                                  // C 4310
  let scale: c_int = xg_get_scale (f);                                  // C 4311
  #[cfg (feature = "have_xinput2")]
  {
    if (*(event as *const XGenericEventCookie)).r#type == GenericEvent   // C 4313
      {
	rec.x = ((*xev).event_x / scale as f64) as c_int;               // C 4315
	rec.y = ((*xev).event_y / scale as f64) as c_int;               // C 4316
      }
    else
      {
	rec.x = (*(event as *const XButtonEvent)).x / scale;            // C 4321
	rec.y = (*(event as *const XButtonEvent)).y / scale;            // C 4322
      }
  }
  #[cfg (not (feature = "have_xinput2"))]
  {
    rec.x = (*(event as *const XButtonEvent)).x / scale;                // C 4321
    rec.y = (*(event as *const XButtonEvent)).y / scale;                // C 4322
  }

  rec.width = 1;                                                        // C 4327
  rec.height = 1;                                                       // C 4328

  iter = list;                                                          // C 4330
  while ! iter.is_null ()                                               // C 4330
    {
      let w: *mut GtkWidget = GTK_WIDGET! ((*iter).data);               // C 4332
      if gtk_widget_get_mapped (w) != 0                                 // C 4333
	  && gtk_widget_intersect (w, (&raw const rec), std::ptr::null_mut ()) != 0
	{ break; }                                                      // C 4334
      iter = g_list_next! (iter);                                       // C 4330 (the `for` step)
    }
  g_list_free (list);                                                   // C 4336
  ! iter.is_null ()                                                     // C 4337
}

/* C 4342's form feed and C 4343-4345's "Scroll bar functions" banner, carried as C's own text.  */
/* C: /***********************************************************************
   C:                       Scroll bar functions
   C:  ***********************************************************************/  */

/* C 4348-4349's comment above the flag, carried as C's own text.  */
/* C: /* Setting scroll bar values invokes the callback.  Use this variable
   C:    to indicate that callback should do nothing.  */  */

/// C 4351: `bool xg_ignore_gtk_scrollbar;` - a non-`static` definition, so the port exports C's
/// symbol (PORTING.md 0.2); this file's own scroll-bar callbacks and `xterm.c`'s thumb setters are
/// its readers and writers.  A zero-initialised C object is `false` for a `bool`.
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub static mut xg_ignore_gtk_scrollbar: bool = false;

/// C 4354/4355: the two `static int`s the theme measurement writes (`scroll_bar_width_for_theme`
/// and `scroll_bar_height_for_theme`; C 4353's one-line comment above them is carried in the note
/// below).  C `static` objects keep their C names, unexported (PORTING.md 0.2), and C's
/// zero-initialisation is the port's `0`.
#[cfg (feature = "use_gtk")]
static mut scroll_bar_width_for_theme: c_int = 0;
#[cfg (feature = "use_gtk")]
static mut scroll_bar_height_for_theme: c_int = 0;

/* C 4357's `#if defined HAVE_PGTK || !defined HAVE_GTK3` - the index-to-widget map exists only
   where Xlib's 32-bit `Window` cannot hold a pointer.  Its `#else` is C 4438 and its `#endif` is
   C 4472; the record, the object and the three functions below belong to that fold (and only
   `xg_get_widget_from_map` has an item in both arms - C 4430 and C 4449).  */

/* C 4359-4361's comment above the record, carried as C's own text.  */
/* C: /* Xlib's `Window' fits in 32 bits.  But we want to store pointers, and they
   C:    may be larger than 32 bits.  Keep a mapping from integer index to widget
   C:    pointers to get around the 32 bit limitation.  */  */

/// C 4363-4368: `static struct { GtkWidget **widgets; ptrdiff_t max_size; ptrdiff_t used; }
/// id_to_widget;` - the anonymous record is named `id_to_widget_s` (PORTING.md 1.3: an anonymous
/// struct must be named) and the object keeps C's name.  Three pointer-wide members on the frozen
/// target, so the record is 24 bytes with no padding and the two asserts below are the port's own
/// reading of it.
#[cfg (all (feature = "use_gtk", any (feature = "have_pgtk", not (feature = "have_gtk3"))))]
#[repr(C)]
pub struct id_to_widget_s
{
  pub widgets: *mut *mut GtkWidget,               // C: `GtkWidget **widgets;`
  pub max_size: ptrdiff_t,                        // C: `ptrdiff_t max_size;`
  pub used: ptrdiff_t,                            // C: `ptrdiff_t used;`
}
#[cfg (all (feature = "use_gtk", any (feature = "have_pgtk", not (feature = "have_gtk3"))))]
const _: () = core::assert! (core::mem::size_of::<id_to_widget_s> () == 24);
#[cfg (all (feature = "use_gtk", any (feature = "have_pgtk", not (feature = "have_gtk3"))))]
const _: () = core::assert! (core::mem::offset_of! (id_to_widget_s, max_size) == 8);
#[cfg (all (feature = "use_gtk", any (feature = "have_pgtk", not (feature = "have_gtk3"))))]
const _: () = core::assert! (core::mem::offset_of! (id_to_widget_s, used) == 16);
/// C 4368: `} id_to_widget;` - the object itself, at C's zero-initialised value (`widgets` is the
/// null pointer, `max_size` and `used` are `0`).
#[cfg (all (feature = "use_gtk", any (feature = "have_pgtk", not (feature = "have_gtk3"))))]
static mut id_to_widget: id_to_widget_s
  = id_to_widget_s { widgets: std::ptr::null_mut (), max_size: 0, used: 0 };

/* C 4370-4371's comment above the increment, carried as C's own text.  */
/* C: /* Grow this much every time we need to allocate more  */  */

/// C 4372: `#define ID_TO_WIDGET_INCR  32` - C's two uses are `ptrdiff_t` arithmetic
/// (`max_size + ID_TO_WIDGET_INCR` and `max_size + ID_TO_WIDGET_INCR`), so the port keeps C's
/// value in that type.
#[cfg (all (feature = "use_gtk", any (feature = "have_pgtk", not (feature = "have_gtk3"))))]
const ID_TO_WIDGET_INCR: ptrdiff_t = 32;

/* ----------------------------------------------------------------------------------------------
   The two names `xg_store_widget_in_map` and the GTK3 arm of `xg_get_widget_from_map` call and no
   mirror in this unit's include graph carries.

   `TYPE_MAXIMUM (Window)` (C 4384) is min-max.h's `#define TYPE_MAXIMUM(t) ...` - a *token* macro
   Rust cannot spell inside an expression, so each unit that needs it carries its own accessor
   (`src/androidterm.rs` 7268's `macro_rules! TYPE_MAXIMUM`; this unit's `input_event_bits!` and
   `GSETTINGS_SCHEMA!` are the same shape).  `xnrealloc` (C 4388) needs no declaration: the
   lisp.h mirror carries it at `include/lisp.rs` 3772 and re-exports it at 3268's `use
   lisp_safe_decls::*;`, which is why the call below is the bare C name (the first draft declared
   it in-unit and `tools/check-mirror-dupes.py` caught the duplicate).  `memory_full_up` (C 4385)
   and `emacs_abort` (C 4411) come from the same mirror (4098/3839).  **No GTK or GDK tree exists on
   this machine**, so `gtk_container_forall` below is UNVERIFIED.
   ---------------------------------------------------------------------------------------------- */
#[cfg (all (feature = "use_gtk", any (feature = "have_pgtk", not (feature = "have_gtk3"))))]
macro_rules! TYPE_MAXIMUM {
  ($t:ty) => { <$t>::MAX };
}

/// C 4374's comment and C 4376-4412: `static ptrdiff_t xg_store_widget_in_map (GtkWidget *w)` -
/// C `static`, so a plain `unsafe fn` (PORTING.md 0.2), and the whole function stands under
/// C 4357's fold.  C's `ptrdiff_t i` serves both `for`s (PORTING.md 2.2: each `for` head is the
/// port's `while` with C's own step at the loop end), C 4384's condition is a comparison C performs
/// in `Window`'s own type (the `#[cfg]` pair at C 4384 spells both faces: `unsigned long` under
/// X11, `int` under pgtk), C 4388's third argument is C's `sizeof (GtkWidget *)`, and
/// C 4385/4388/4411's calls are the `include/lisp.rs` prototypes.
#[cfg (all (feature = "use_gtk", any (feature = "have_pgtk", not (feature = "have_gtk3"))))]
unsafe fn xg_store_widget_in_map (w: *mut GtkWidget) -> ptrdiff_t   // C 4376-4412
{
  let mut i: ptrdiff_t;                                                 // C 4379

  if id_to_widget.max_size == id_to_widget.used                         // C 4381
    {
      let mut new_size: ptrdiff_t;                                      // C 4383
      /* C 4384's test is arithmetic in `Window`'s own type, and the two faces spell that type
	 differently - `unsigned long` under X11 (`include/xlib.rs` 1144), `int` under pgtk
	 (`include/pgtkgui.rs` 102, C 49's `typedef int Window;`) - so the arm is chosen here the way
	 the file chooses its other C-arm pairs.  C's `int` constant widens into `Window`'s type and
	 the `ptrdiff_t` right side converts at the comparison, which keeps `unsigned long` here.  */
      #[cfg (feature = "have_pgtk")]
      { if ((TYPE_MAXIMUM! (Window) - ID_TO_WIDGET_INCR as c_int) as ptrdiff_t)
	  < id_to_widget.max_size
	  { memory_full_up (); } }                                      // C 4384-4385
      #[cfg (not (feature = "have_pgtk"))]
      { if (TYPE_MAXIMUM! (Window) - ID_TO_WIDGET_INCR as c_ulong)
	  < id_to_widget.max_size as c_ulong
	  { memory_full_up (); } }                                      // C 4384-4385

      new_size = id_to_widget.max_size + ID_TO_WIDGET_INCR;             // C 4387
      id_to_widget.widgets = xnrealloc (id_to_widget.widgets as *mut c_void,   // C 4388
					new_size,
					core::mem::size_of::<*mut GtkWidget> () as ptrdiff_t)
	as *mut *mut GtkWidget;

      i = id_to_widget.max_size;                                        // C 4391 (the `for` head)
      while i < new_size
        {
          *id_to_widget.widgets.offset (i as isize) = std::ptr::null_mut ();   // C 4392
          i += 1;                                                       // C 4391 (the `for` step)
        }
      id_to_widget.max_size = new_size;                                 // C 4393
    }

  /* C 4396-4398's comment, carried as C's own text.  */
  /* C: /* Just loop over the array and find a free place.  After all,
     C:    how many scroll bars are we creating?  Should be a small number.
     C:    The check above guarantees we will find a free place.  */  */
  i = 0;                                                                // C 4399 (the `for` head)
  while i < id_to_widget.max_size
    {
      if (*id_to_widget.widgets.offset (i as isize)).is_null ()         // C 4401
        {
          *id_to_widget.widgets.offset (i as isize) = w;                // C 4403
          id_to_widget.used += 1;                                       // C 4404

          return i;                                                     // C 4406
        }
      i += 1;                                                           // C 4399 (the `for` step)
    }

  /* Should never end up here  */
  emacs_abort ();                                                       // C 4411
}

/// C 4414-4415's comment and C 4417-4425: `static void xg_remove_widget_from_map (ptrdiff_t idx)`
/// - the map arm's removal, which C 4420's two tests guard so that `used` only ever counts live
/// entries.
#[cfg (all (feature = "use_gtk", any (feature = "have_pgtk", not (feature = "have_gtk3"))))]
unsafe fn xg_remove_widget_from_map (idx: ptrdiff_t)   // C 4417-4425
{
  if idx < id_to_widget.max_size
      && ! (*id_to_widget.widgets.offset (idx as isize)).is_null ()     // C 4420
    {
      *id_to_widget.widgets.offset (idx as isize) = std::ptr::null_mut ();   // C 4422
      id_to_widget.used -= 1;                                           // C 4423
    }
}

/// C 4427's comment and C 4429-4436: the map arm's `static GtkWidget *xg_get_widget_from_map
/// (ptrdiff_t idx, Display *dpy)` - the lookup C 4432 does, and C 4435's `0` is the null pointer.
/// `dpy` is unused in this arm of C too (the `#else` arm's `xg_get_widget_from_map` is the one that
/// needs it), and keeping C's signature keeps the two arms one function - through the file's
/// `xp_display` alias, because C's own `Display` is Xlib's in one face and `GdkDisplay` in the
/// other and this parameter has to agree with `FRAME_X_DISPLAY!`'s type in both (measured: the
/// pgtk probe read one `E0308` when it did not, the eighteenth slice's `xg_remove_scroll_bar` being
/// the first caller either arm set compiles).
#[cfg (all (feature = "use_gtk", any (feature = "have_pgtk", not (feature = "have_gtk3"))))]
unsafe fn xg_get_widget_from_map (idx: ptrdiff_t, dpy: *mut xp_display)
  -> *mut GtkWidget                                                     // C 4429-4436
{
  if idx < id_to_widget.max_size
      && ! (*id_to_widget.widgets.offset (idx as isize)).is_null ()     // C 4432
    { return *id_to_widget.widgets.offset (idx as isize); }             // C 4433

  return std::ptr::null_mut ();                                         // C 4435
}

/* C 4438's `#else` - the GTK3 arm, where a `GdkWindow` *is* the index and the widget is found by
   walking the event box's children.  Its `#endif` is C 4472.  */

/// C 4439-4446: `static void find_scrollbar_cb (GtkWidget *widget, gpointer user_data)` - the
/// `forall` callback C 4464-4465 hands to `gtk_container_forall`, so it carries the C ABI (the
/// `menuitem_destroy_callback` shape).  C's `GtkWidget **scroll_bar = user_data;` is the port's
/// cast (a `gpointer` parameter arrives as `*mut c_void`) and C 4444's `GTK_IS_SCROLLBAR` is one of
/// the two family macros this slice adds to the mirror.
#[cfg (all (feature = "use_gtk", feature = "have_gtk3", not (feature = "have_pgtk")))]
unsafe extern "C" fn find_scrollbar_cb (widget: *mut GtkWidget, user_data: gpointer)  // C 4439-4446
{
  let scroll_bar: *mut *mut GtkWidget = user_data as *mut *mut GtkWidget;   // C 4442

  if GTK_IS_SCROLLBAR! (widget)                                         // C 4444
    { *scroll_bar = widget; }                                           // C 4445
}

/// C 4448-4471: the GTK3 arm's `static GtkWidget *xg_get_widget_from_map (ptrdiff_t window,
/// Display *dpy)` - look the display's `GdkWindow` up from the index (C 4455's `(Window) window`
/// is the port's cast, since this arm's index is C's `ptrdiff_t`), build C 4458's synthetic
/// `GdkEvent` (the port's zeroed union, PORTING.md 1.5: C leaves it uninitialised and writes both
/// members it reads - the C 1918/1922 shape this file already uses for the same call), ask GTK
/// which widget the event belongs to, and then let C 4464-4465's `gtk_container_forall` walk the
/// widget's children for a `GtkScrollbar`.  C 4444's test and C 4463's `GTK_IS_EVENT_BOX` are the
/// mirror's two new macros, C 4469's function is declared in-unit below (`src/xwidget.rs` 504-506
/// already carries its own copy, Owed 18's class), and the callback argument is the port's
/// `Some (find_scrollbar_cb)` because the parameter's type is `GtkCallback`, an `Option` - the
/// `src/xwidget.rs` 1972 shape.  C 4468's `NULL` is the null pointer.
#[cfg (all (feature = "use_gtk", feature = "have_gtk3", not (feature = "have_pgtk")))]
unsafe fn xg_get_widget_from_map (window: ptrdiff_t, dpy: *mut Display)
  -> *mut GtkWidget                                                     // C 4448-4471
{
  let mut gwdesc: *mut GtkWidget;                                       // C 4451
  let mut scroll_bar: *mut GtkWidget = std::ptr::null_mut ();           // C 4451 (`= NULL`)
  let mut gdkwin: gpointer;                                             // C 4452

  gdkwin = gdk_x11_window_lookup_for_display (gdk_x11_lookup_xdisplay (dpy),   // C 4454
					      window as Window);        // C 4455
  if ! gdkwin.is_null ()                                                // C 4456
    {
      let mut event: GdkEvent = core::mem::zeroed ();                   // C 4458
      event.any.window = gdkwin as *mut GdkWindow;                      // C 4459
      event.any.r#type = GDK_NOTHING;                                   // C 4460
      gwdesc = gtk_get_event_widget ((&raw mut event));                 // C 4461

      if ! gwdesc.is_null () && GTK_IS_EVENT_BOX! (gwdesc)              // C 4463
        {
          gtk_container_forall (GTK_CONTAINER! (gwdesc), Some (find_scrollbar_cb),   // C 4464
                                (&raw mut scroll_bar) as gpointer);     // C 4465
        }
    }
  else
    { return std::ptr::null_mut (); }                                   // C 4468

  return scroll_bar;                                                    // C 4470
}

/* C 4464's `gtk_container_forall` (gtk/gtkcontainer.h: `void gtk_container_forall (GtkContainer
   *container, GtkCallback callback, gpointer callback_data);`) - `src/xwidget.rs` 504-506 already
   carries its own copy, so a mirror item would be an `E0428` there (the class Owed 10/Owed 12
   record); the unit carries it at the use site.  **UNVERIFIED.**  */
#[cfg (all (feature = "use_gtk", feature = "have_gtk3", not (feature = "have_pgtk")))]
unsafe extern "C" {
  pub fn gtk_container_forall (container: *mut GtkContainer, callback: GtkCallback,
			       callback_data: gpointer);
}

/* C 4472's `#endif` closes C 4357's `#if defined HAVE_PGTK || !defined HAVE_GTK3`.  */

/* ----------------------------------------------------------------------------------------------
   The GTK, GLib and `gtkutil.h` names the four definitions below need and no mirror in the unit's
   include graph carries.

   `GtkAdjustment` (gtk/gtkadjustment.h) is a record `src/pgtkterm.rs` 5759 already declares, and
   that unit `include!`s `include/gtk.rs` - so the mirror cannot take the name without an `E0428`
   there (Owed 10/Owed 12/Owed 18's class).  The same reason keeps `gtk_adjustment_new`, GTK3's
   `gtk_scrollbar_new`, GTK2's two scrollbar constructors and the `GTK_ADJUSTMENT` cast in the unit:
   every one of them names that record.  `g_object_ref_sink` (gobject/gobject.h 509-510) is declared
   by `src/xsettings.rs` 337-338, a unit that includes the mirror too, so it stands here as well.
   The four bounds are `gtkutil.h` 38-42's macros, whose home `include/gtkutil.rs` is a placeholder
   (Owed 10/Owed 11).  GTK2's `GtkObject` and `gtk_widget_style_get` are fresh names - no unit
   declares either - so this round's mirror takes them.  **No GTK tree exists on this machine**, so
   every prototype and every value here is UNVERIFIED.
   ---------------------------------------------------------------------------------------------- */
/// C: gtk/gtkadjustment.h: `typedef struct _GtkAdjustment GtkAdjustment;` - the record C 4478's
/// `vadj` points at, the target of C 4486/4510's `GTK_ADJUSTMENT` cast and the parameter type GTK3's
/// `gtk_scrollbar_new` takes.  It is declared in **both** GTK faces, because GTK2 has the record too
/// (C 4480's `#else` arm casts an `GtkObject *` to it).  The `_private: [u8; 0]` head is the port's
/// opaque stand-in - the same head `src/pgtkterm.rs` 5759 carries for its own copy - and **no size
/// or offset assertion is written, because the layout is GTK's and no GTK tree is on this machine**
/// (P-88 2).
#[cfg (feature = "use_gtk")]
#[repr(C)]
pub struct GtkAdjustment
{
  _private: [u8; 0],
}
/// C: gtk/gtkadjustment.h: `#define GTK_ADJUSTMENT(obj)` - C 4486/4510's two checked casts, each
/// keeping the macro's name and its result type (the GLib cast chain is owed, as the mirror's other
/// casts are).  It is the unit's macro because its expansion names the unit's record.
#[cfg (feature = "use_gtk")]
macro_rules! GTK_ADJUSTMENT {
  ($o:expr) => { ($o) as *mut GtkAdjustment };
}
/// C: gtk/gtkadjustment.h: `GtkAdjustment *gtk_adjustment_new (gdouble value, gdouble lower, gdouble
/// upper, gdouble step_increment, gdouble page_increment, gdouble page_size);` - C 4485/4509's
/// six-argument calls.  GTK2's face of the same function returns `GtkObject *` instead, which is what
/// C 4480/4504's declarations of `vadj`/`hadj` prove, so the two arms differ in their return type
/// alone.  `gdouble` is `c_double` (the mirror's 40-41 has `gint`/`gboolean` and no `gdouble` row;
/// `src/pgtkterm.rs` 5773 carries its own copy, Owed 11).  **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", feature = "have_gtk3"))]
unsafe extern "C" {
  pub fn gtk_adjustment_new (value: c_double, lower: c_double, upper: c_double,
			     step_increment: c_double, page_increment: c_double,
			     page_size: c_double) -> *mut GtkAdjustment;
}
#[cfg (all (feature = "use_gtk", not (feature = "have_gtk3")))]
unsafe extern "C" {
  pub fn gtk_adjustment_new (value: c_double, lower: c_double, upper: c_double,
			     step_increment: c_double, page_increment: c_double,
			     page_size: c_double) -> *mut GtkObject;
}
/// C: gtk/gtkscrollbar.h: `GtkWidget *gtk_scrollbar_new (GtkOrientation orientation, GtkAdjustment
/// *adjustment);` - GTK3's function, whose GTK2 face is C 122-124's macro (carried above at C's own
/// position).  C 4486/4510 keep C's text in both arms, so the port's uniform spelling is the macro
/// form, which forwards to this function here - the `gtk_box_new` and `gtk_font_chooser_dialog_new`
/// shape (`include/gtk.rs` 1507-1519 and 2566-2572, whose note already names `gtk_scrollbar_new` as
/// the family's next member).  Its parameter type is what keeps it out of the mirror.
/// **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", feature = "have_gtk3"))]
unsafe extern "C" {
  pub fn gtk_scrollbar_new (orientation: GtkOrientation,
			    adjustment: *mut GtkAdjustment) -> *mut GtkWidget;
}
#[cfg (all (feature = "use_gtk", feature = "have_gtk3"))]
macro_rules! gtk_scrollbar_new {
  ($ori:expr, $adj:expr) => { gtk_scrollbar_new ($ori, $adj) };
}
/// C: gtk/gtk.h (GTK2's, inside C 119-124's `#ifndef HAVE_GTK3`): `GtkWidget *gtk_hscrollbar_new
/// (GtkAdjustment *hadjustment);` and `GtkWidget *gtk_vscrollbar_new (GtkAdjustment *vadjustment);`
/// - the two constructors C 122-124's macro body calls, and the first slice whose call sites expand
/// that macro (C 4486/4510).  **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", not (feature = "have_gtk3")))]
unsafe extern "C" {
  pub fn gtk_hscrollbar_new (hadjustment: *mut GtkAdjustment) -> *mut GtkWidget;
  pub fn gtk_vscrollbar_new (vadjustment: *mut GtkAdjustment) -> *mut GtkWidget;
}
/// C: gobject/gobject.h 509-510: `gpointer g_object_ref_sink (gpointer object);` - C 4487/4511's sink
/// of the freshly created scroll bar's floating reference.  `src/xsettings.rs` 337-338 declares the
/// same name and that unit also `include!`s the mirror, so this copy stands at the use site, spelled
/// exactly as that one is (Owed 18's class).
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  pub fn g_object_ref_sink (object: gpointer) -> gpointer;
}
/// C: gtkutil.h 38-42: `#define XG_SB_MIN 1`, `#define XG_SB_MAX 10000000` and the `YG_` pair (the
/// same two values on the other axis) - the bounds C 4485/4509 hand to `gtk_adjustment_new`'s
/// `gdouble` parameters, so each of those call sites carries C's implicit integer-to-`double`
/// conversion as an explicit `as c_double` (the file's `scale as f64` shape).  They stand here
/// because `include/gtkutil.rs` is a placeholder (Owed 10/Owed 11); the `XG_SB_RANGE` C 40 also
/// defines is declared with them here (the slice that reads it), while **`YG_SB_RANGE` (C 43) is
/// carried by nothing**: no C text in the tree reads it (`gtkutil.h` 43 is its only line), so the
/// port's rule to carry what the reference's text touches leaves it out.
#[cfg (feature = "use_gtk")]
const XG_SB_MIN: c_int = 1;              // gtkutil.h 38
#[cfg (feature = "use_gtk")]
const XG_SB_MAX: c_int = 10000000;       // gtkutil.h 39
#[cfg (feature = "use_gtk")]
const YG_SB_MIN: c_int = 1;              // gtkutil.h 41
#[cfg (feature = "use_gtk")]
const YG_SB_MAX: c_int = 10000000;       // gtkutil.h 42
/// C: gtkutil.h 40: `#define XG_SB_RANGE (XG_SB_MAX-XG_SB_MIN)` - C 5033/5034's span, kept as
/// C's own expression over the two bounds above (its `YG_` sibling, C 43, arrives with the
/// horizontal thumb setter in the next slice).
#[cfg (feature = "use_gtk")]
const XG_SB_RANGE: c_int = XG_SB_MAX - XG_SB_MIN;   // gtkutil.h 40

/* C 4473's blank and C 4474-4496.  */

/// C 4475-4496: `static void update_theme_scrollbar_width (void)` - the theme's scroll-bar width,
/// measured by building a vertical scroll bar and reading its style, and the value
/// `xg_get_default_scrollbar_width` below returns.  C `static`, so a plain `unsafe fn` (PORTING.md
/// 0.2).  C 4477/4492's `HAVE_GTK3` pair is the port's `#[cfg]` pair: `vadj` is `GtkAdjustment *` in
/// the GTK3 arm and `GtkObject *` in the GTK2 one (C 4478/4480's own declarations), and C 4492-4494's
/// width floor belongs to the GTK2 arm alone.  C 4486's call keeps one spelling in both arms through
/// the macro form C itself gives it (C 122-124's macro in GTK2, the forwarding macro above in GTK3).
#[cfg (feature = "use_gtk")]
unsafe fn update_theme_scrollbar_width ()   // C 4475-4496
{
  /* C 4477's `#ifdef HAVE_GTK3`; its `#else` is C 4479.  */
  #[cfg (feature = "have_gtk3")]
  let vadj: *mut GtkAdjustment;                                        // C 4478
  #[cfg (not (feature = "have_gtk3"))]
  let vadj: *mut GtkObject;                                            // C 4480
  let wscroll: *mut GtkWidget;                                         // C 4482
  let mut w: c_int = 0;                                                // C 4483
  let mut b: c_int = 0;

  vadj = gtk_adjustment_new (XG_SB_MIN as c_double, XG_SB_MIN as c_double,   // C 4485
			     XG_SB_MAX as c_double, 0.1, 0.1, 0.1);
  wscroll = gtk_scrollbar_new! (GTK_ORIENTATION_VERTICAL, GTK_ADJUSTMENT! (vadj));   // C 4486
  g_object_ref_sink (G_OBJECT! (wscroll) as gpointer);                 // C 4487
  gtk_widget_style_get (wscroll, c"slider-width".as_ptr (), (&raw mut w),   // C 4488
			c"trough-border".as_ptr (), (&raw mut b), std::ptr::null::<c_char> ());
  gtk_widget_destroy (wscroll);                                        // C 4489
  g_object_unref (G_OBJECT! (wscroll) as gpointer);                    // C 4490
  w += 2*b;                                                            // C 4491
  /* C 4492's `#ifndef HAVE_GTK3`, whose one statement is C 4493.  */
  #[cfg (not (feature = "have_gtk3"))]
  { if w < 16 { w = 16; } }                                            // C 4493
  scroll_bar_width_for_theme = w;                                      // C 4495
}

/// C 4498-4518: `static void update_theme_scrollbar_height (void)` - the same measurement on the
/// other axis, with `YG_SB_*`'s bounds, `GTK_ORIENTATION_HORIZONTAL` and C 4498's own comment (C
/// 4497's blank is the one between the two).  Two of its lines differ from the width function's for
/// C's own reasons: C 4501's `HAVE_GTK3` pair declares `hadj` (C 4502/4504), and C 4516's floor
/// stands **outside** that pair, because it is the `trough-border` reading that needs it in both
/// faces here.
#[cfg (feature = "use_gtk")]
unsafe fn update_theme_scrollbar_height ()   // C 4499-4518
{
  /* C 4501's `#ifdef HAVE_GTK3`; its `#else` is C 4503.  */
  #[cfg (feature = "have_gtk3")]
  let hadj: *mut GtkAdjustment;                                        // C 4502
  #[cfg (not (feature = "have_gtk3"))]
  let hadj: *mut GtkObject;                                            // C 4504
  let wscroll: *mut GtkWidget;                                         // C 4506
  let mut w: c_int = 0;                                                // C 4507
  let mut b: c_int = 0;

  hadj = gtk_adjustment_new (YG_SB_MIN as c_double, YG_SB_MIN as c_double,   // C 4509
			     YG_SB_MAX as c_double, 0.1, 0.1, 0.1);
  wscroll = gtk_scrollbar_new! (GTK_ORIENTATION_HORIZONTAL, GTK_ADJUSTMENT! (hadj));   // C 4510
  g_object_ref_sink (G_OBJECT! (wscroll) as gpointer);                 // C 4511
  gtk_widget_style_get (wscroll, c"slider-width".as_ptr (), (&raw mut w),   // C 4512
			c"trough-border".as_ptr (), (&raw mut b), std::ptr::null::<c_char> ());
  gtk_widget_destroy (wscroll);                                        // C 4513
  g_object_unref (G_OBJECT! (wscroll) as gpointer);                    // C 4514
  w += 2*b;                                                            // C 4515
  if w < 12 { w = 12; }                                                // C 4516
  scroll_bar_height_for_theme = w;                                     // C 4517
}

/* C 4519's blank.  */

/// C 4520-4524: `int xg_get_default_scrollbar_width (struct frame *f)` - non-`static` (`gtkutil.h`
/// declares both readers and `xterm.c` calls them), so `#[unsafe(no_mangle)]` with the C ABI.  C
/// 4523's product is `c_int` times `xg_get_scale (f)` (`static int` and `int` in C), which is the
/// port's `c_int`, i.e. C's return type.
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_get_default_scrollbar_width (f: *mut frame) -> c_int   // C 4520-4524
{
  return scroll_bar_width_for_theme * xg_get_scale (f);                 // C 4523
}

/// C 4526-4531: `int xg_get_default_scrollbar_height (struct frame *f)` - the height reader, whose
/// body multiplies the *width* because GTK offers no default height; C 4529's comment says so and is
/// carried below as C's own text.
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_get_default_scrollbar_height (f: *mut frame) -> c_int   // C 4526-4531
{
  /* Apparently there's no default height for themes.  */
  return scroll_bar_width_for_theme * xg_get_scale (f);                 // C 4530
}

/* C 4533's `#ifndef HAVE_GTK3` (its `#endif` is C 4554), C 4534-4535's comment and C 4537-4553.  */

/// C 4535's two comment lines are carried below as C's own text, and C 4537-4553 is
/// `ptrdiff_t xg_get_scroll_id_for_window (Display *dpy, Window wid)` - non-`static` (`gtkutil.h`
/// declares it and `xterm.c`'s scroll-bar code calls it), so `#[unsafe(no_mangle)]` with the C ABI.
/// It is slice 15's map read backwards: look the X window's widget up, then walk `id_to_widget` for
/// that pointer and answer its index, or C 4552's `-1`.  C 4547's `for` is the port's `while` with
/// C's own step at the loop end (PORTING.md 2.2), and C 4548's `widgets[idx]` is the `.offset (…)`
/// spelling a raw pointer needs (slice 15's seven sites).
/* C: /* Return the scrollbar id for X Window WID on display DPY.
   C:    Return -1 if WID not in id_to_widget.  */  */
#[cfg (all (feature = "use_gtk", not (feature = "have_gtk3")))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_get_scroll_id_for_window (dpy: *mut Display, wid: Window)
  -> ptrdiff_t                                             // C 4538-4553
{
  let mut idx: ptrdiff_t;                                              // C 4540
  let w: *mut GtkWidget;                                               // C 4541

  w = xg_win_to_widget (dpy, wid);                                     // C 4543

  if ! w.is_null ()                                                    // C 4545
    {
      idx = 0;                                                         // C 4547 (the `for` head)
      while idx < id_to_widget.max_size
	{
	  if *id_to_widget.widgets.offset (idx as isize) == w              // C 4548
	    { return idx; }                                                // C 4549
	  idx += 1;                                                        // C 4547 (the `for` step)
	}
    }

  return -1;                                                           // C 4552
}

/* C 4556-4558's comment above the destroy handler, carried as C's own text, then C 4560's
   `#if !defined HAVE_GTK3 || defined HAVE_PGTK` (its `#endif` is C 4567).  */

/// C 4556-4558's comment, C's own text.
/* C: /* Callback invoked when scroll bar WIDGET is destroyed.
   C:    DATA is the index into id_to_widget for WIDGET.
   C:    We free pointer to last scroll bar values here and remove the index.  */  */
/// C 4561-4566: `static void xg_gtk_scroll_destroy (GtkWidget *widget, gpointer data)` - the
/// `destroy` signal handler the scroll-bar creation connects in this face; it carries the C ABI
/// because a GObject signal handler does, and C leaves `widget` unused as well.  C 4564's
/// `(intptr_t) data` is the port's `as intptr_t` (`include/lisp.rs` 1077's `isize`), and C 4565's
/// call is slice 15's `xg_remove_widget_from_map`, which carries the same gate.
#[cfg (all (feature = "use_gtk", any (feature = "have_pgtk", not (feature = "have_gtk3"))))]
unsafe extern "C" fn xg_gtk_scroll_destroy (widget: *mut GtkWidget, data: gpointer)   // C 4561-4566
{
  let id: intptr_t = data as intptr_t;                                 // C 4564
  xg_remove_widget_from_map (id);                                      // C 4565
}

/* C 4568's blank and C 4569's `#if defined HAVE_GTK3 && !defined HAVE_PGTK` (its `#endif` is
   C 4593).  */

/// C 4570-4592: `static void xg_scroll_bar_size_allocate_cb (GtkWidget *widget, GdkRectangle
/// *allocation, gpointer user_data)` - the GTK3/X11 `size-allocate` handler: a configure event in
/// hand is forwarded to `x_scroll_bar_configure` as is, otherwise C 4582-4590's synthetic event is
/// filled from the allocation and consumed the same way.  C 4575's `gtk_get_current_event` and
/// C 4588's `gtk_widget_get_window` come from the mirror, C 4578's `event->any.type` is the
/// `(*event).any.r#type` spelling this file uses for the union (`src/xwidget.rs` 1000's shape),
/// C 4583's `FALSE` is the mirror's `gboolean` while the member is `gint8`, so the store is
/// `FALSE as i8` (the `w32.rs` `FALSE as DWORD` shape), and C 4576's uninitialised `GdkEvent dummy`
/// is the port's zeroed value (PORTING.md 1.5 - C itself writes every member it reads).
#[cfg (all (feature = "use_gtk", feature = "have_gtk3", not (feature = "have_pgtk")))]
unsafe extern "C" fn xg_scroll_bar_size_allocate_cb (widget: *mut GtkWidget,
						     allocation: *mut GdkRectangle,
						     user_data: gpointer)   // C 4570-4592
{
  let event: *mut GdkEvent = gtk_get_current_event ();                 // C 4575
  let mut dummy: GdkEvent = std::mem::zeroed ();                       // C 4576

  if ! event.is_null () && (*event).any.r#type == GDK_CONFIGURE        // C 4578
    { x_scroll_bar_configure (event); }                                // C 4579
  else
    {
      /* These are the only fields used by x_scroll_bar_configure.  */
      dummy.configure.send_event = FALSE as i8;                        // C 4583
      dummy.configure.x = (*allocation).x;                             // C 4584
      dummy.configure.y = (*allocation).y;                             // C 4585
      dummy.configure.width = (*allocation).width;                     // C 4586
      dummy.configure.height = (*allocation).height;                   // C 4587
      dummy.configure.window = gtk_widget_get_window (widget);         // C 4588

      x_scroll_bar_configure ((&raw mut dummy));                       // C 4590
    }
}

/* `x_scroll_bar_configure` (xterm.h 1848: `extern void x_scroll_bar_configure (GdkEvent *);`,
   defined by `xterm.c` 18058-18084 and carried by `src/xterm.rs` 29944) is a same-program
   declaration no mirror in this unit's graph carries - `include/xterm.rs` does not have it, and
   that unit's own note names this file's C 4579/4590 as its two callers.  It stands here under the
   gate its definition carries (`src/xterm.rs` 29943's `all (have_x_windows, have_gtk3)`), which the
   X11-GTK3 face satisfies; the move back into `include/xterm.rs` is Owed 18's class.
   **UNVERIFIED** (GDK is not on this machine).  */
#[cfg (all (feature = "use_gtk", feature = "have_gtk3", not (feature = "have_pgtk")))]
unsafe extern "C" {
  pub fn x_scroll_bar_configure (event: *mut GdkEvent);                // xterm.h 1848
}

/* ----------------------------------------------------------------------------------------------
   The GTK names `xg_finish_scroll_bar_creation` needs and no mirror in the unit's include graph
   carries.

   `GtkRange` (gtk/gtkrange.h) is GTK2's record and the target of C 4611's `GTK_RANGE` cast; like
   `GtkAdjustment` above, `src/pgtkterm.rs` 5757 declares it and that unit `include!`s the mirror,
   so the unit carries its own copy (Owed 18).  The cast macro expands to that record, which is why
   it is the unit's too, and `gtk_range_set_update_policy` takes the record.  `gtk_event_box_new`
   (gtk/gtkeventbox.h) is needed in **every** GTK face (C 4603 is not inside a fold) and
   `src/pgtkterm.rs` 5221 declares it for its own C 3708, so it stands here as well.
   `GtkUpdateType` - the type C 4611's `GTK_UPDATE_CONTINUOUS` belongs to - is the round's one
   **mirror** addition (no unit declares it); the enumerator itself is left undeclared with Owed 6's
   other GTK2 values, which is why the C face reads one more `cannot find value` row after this
   slice.  **No GTK tree exists on this machine**, so every prototype here is UNVERIFIED.
   ---------------------------------------------------------------------------------------------- */
/// C: gtk/gtkrange.h: `typedef struct _GtkRange GtkRange;` - the record C 4611's and C
/// 5011/5053/5061/5062's `GTK_RANGE (wscroll)` produce.  The `_private: [u8; 0]` head is the port's
/// opaque stand-in, the same head `src/pgtkterm.rs` 5757 carries for its own copy (the
/// `GtkAdjustment` shape above).  **Sizes UNVERIFIED.**  The slice-22 round widens the gate from
/// `not (have_gtk3)` to `use_gtk`: C 5011/5053/5061/5062 use the cast **outside** any GTK2 fold
/// (GTK3 has the same header and the same record), and the `use_gtk` face is what the two thumb
/// setters need - the slice-14 `GTK_IS_MENU_BAR` widening's class.
#[cfg (feature = "use_gtk")]
#[repr(C)]
pub struct GtkRange
{
  _private: [u8; 0],
}
/// C: gtk/gtkrange.h: `#define GTK_RANGE(obj)` - C 4611's and C 5011/5053/5061/5062's checked
/// casts, keeping the macro's name and its result type (the GLib cast chain is owed, as the
/// mirror's other casts are).  It is the unit's macro because its expansion names the unit's
/// record, and its gate is that record's (`use_gtk` - see the note above).
#[cfg (feature = "use_gtk")]
macro_rules! GTK_RANGE {
  ($o:expr) => { ($o) as *mut GtkRange };
}
/// C: gtk/gtkrange.h (GTK2's): `void gtk_range_set_update_policy (GtkRange *range, GtkUpdateType
/// policy);` - C 4611's call, whose `GTK_UPDATE_CONTINUOUS` argument stays C's name (the mirror
/// carries the type and not the enumerator).  **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", not (feature = "have_gtk3")))]
unsafe extern "C" {
  pub fn gtk_range_set_update_policy (range: *mut GtkRange, policy: GtkUpdateType);
}

/* ----------------------------------------------------------------------------------------------
   The GtkRange/GtkAdjustment entry points the two thumb setters need and no mirror in the unit's
   include graph carries.

   Every one of them names a record the mirror cannot have - `GtkRange` and `GtkAdjustment` are the
   unit's own declarations above, because `src/pgtkterm.rs` 5757/5759 declares both over this mirror
   (Owed 18) - so they stand here too, in both GTK faces (C's calls are outside every fold).
   `gtk_range_get_adjustment` and `gtk_adjustment_get_page_size` are the two that unit also declares
   for its own C 4011/4023/4031; the rest are fresh names.  **No GTK tree exists on this machine**,
   so every prototype here is UNVERIFIED.
   ---------------------------------------------------------------------------------------------- */
/// C: gtk/gtkrange.h: `gdouble gtk_range_get_value (GtkRange *range);` - C 4983's call through the
/// unit's `int_gtk_range_get_value` and C 5053/5061's direct reads.  **UNVERIFIED.**
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  pub fn gtk_range_get_value (range: *mut GtkRange) -> c_double;
  /// C 5011: `adj = gtk_range_get_adjustment (GTK_RANGE (wscroll));`
  /// C: gtk/gtkrange.h: `GtkAdjustment *gtk_range_get_adjustment (GtkRange *range);`
  pub fn gtk_range_get_adjustment (range: *mut GtkRange) -> *mut GtkAdjustment;
  /// C 5062: `gtk_range_set_value (GTK_RANGE (wscroll), (gdouble)value);`
  /// C: gtk/gtkrange.h: `void gtk_range_set_value (GtkRange *range, gdouble value);`
  pub fn gtk_range_set_value (range: *mut GtkRange, value: c_double);
  /// C 5039/5042: `gtk_adjustment_get_page_size (adj)` and `gtk_adjustment_get_step_increment (adj)`
  /// (both `gdouble`, truncated by C 5039/5042's `int` targets).
  /// C: gtk/gtkadjustment.h: `gdouble gtk_adjustment_get_page_size (GtkAdjustment *adjustment);`
  pub fn gtk_adjustment_get_page_size (adjustment: *mut GtkAdjustment) -> c_double;
  /// C: gtk/gtkadjustment.h: `gdouble gtk_adjustment_get_step_increment (GtkAdjustment
  /// *adjustment);`
  pub fn gtk_adjustment_get_step_increment (adjustment: *mut GtkAdjustment) -> c_double;
  /// C 5045/5046/5048: the three writers of the adjustment's page, step and page-increment.
  /// C: gtk/gtkadjustment.h: `void gtk_adjustment_set_page_size (GtkAdjustment *adjustment, gdouble
  /// page_size);`
  pub fn gtk_adjustment_set_page_size (adjustment: *mut GtkAdjustment, page_size: c_double);
  /// C: gtk/gtkadjustment.h: `void gtk_adjustment_set_step_increment (GtkAdjustment *adjustment,
  /// gdouble step_increment);`
  pub fn gtk_adjustment_set_step_increment (adjustment: *mut GtkAdjustment,
					    step_increment: c_double);
  /// C: gtk/gtkadjustment.h: `void gtk_adjustment_set_page_increment (GtkAdjustment *adjustment,
  /// gdouble page_increment);`
  pub fn gtk_adjustment_set_page_increment (adjustment: *mut GtkAdjustment,
					    page_increment: c_double);
  /// C 5065 (under C 5063's `#if ! GTK_CHECK_VERSION (3, 18, 0)`): `gtk_adjustment_changed (adj);`
  /// C: gtk/gtkadjustment.h: `void gtk_adjustment_changed (GtkAdjustment *adjustment);`
  pub fn gtk_adjustment_changed (adjustment: *mut GtkAdjustment);
  /// C 5102-5104: `gtk_adjustment_configure (adj, (gdouble) value, ...);`
  /// C: gtk/gtkadjustment.h: `void gtk_adjustment_configure (GtkAdjustment *adjustment, gdouble
  /// value, gdouble lower, gdouble upper, gdouble step_increment, gdouble page_increment, gdouble
  /// page_size);` - C 5102-5104's six-argument write, ungated in C (the horizontal setter calls it
  /// in both GTK faces).  **UNVERIFIED.**
  pub fn gtk_adjustment_configure (adjustment: *mut GtkAdjustment, value: c_double,
				   lower: c_double, upper: c_double,
				   step_increment: c_double, page_increment: c_double,
				   page_size: c_double);
}
/// C: gtk/gtkeventbox.h: `GtkWidget *gtk_event_box_new (void);` - C 4603's call, the event box
/// every GTK face wraps its scroll bar in.  `src/pgtkterm.rs` 5221 declares the same name for its
/// own C 3708, so the mirror cannot carry it (Owed 18's class).  **UNVERIFIED.**
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  pub fn gtk_event_box_new () -> *mut GtkWidget;
}

/// C 4595-4686: `static void xg_finish_scroll_bar_creation (struct frame *f, GtkWidget *wscroll,
/// struct scroll_bar *bar, GCallback scroll_callback, GCallback end_callback, const char
/// *scroll_bar_name)` - the tail both scroll-bar constructors share: name the widget, remember the
/// frame on it (`XG_FRAME_DATA`), connect the four signals (the `size-allocate` one in the
/// GTK3/X11 face and the `destroy` pair in the map face), put the widget inside an event box on the
/// frame's edit widget, realize the box so it becomes a real X window, and install the theme's two
/// CSS providers in the GTK3 face.  C `static`, so a plain `unsafe fn` (PORTING.md 0.2).
///
/// The five folds are the port's `#[cfg]`s: C 4604's `HAVE_GTK3` (the two providers' declarations),
/// C 4610's `#ifndef HAVE_GTK3` (the update policy), C 4615's `have_gtk3 && !have_pgtk`
/// (the `size-allocate` connection), C 4621's `have_pgtk || !have_gtk3` (the map store, its
/// `destroy` connection and C 4683's same condition around the `x_window` store), C 4655's pgtk
/// `#ifdef` / C 4657's `#elif have_gtk3` / C 4660's `#else` (the three `GTK_WIDGET_TO_X_WIN` shapes),
/// C 4667's `HAVE_GTK3` (the provider block with C 4677's `#ifndef HAVE_PGTK` inside it).
/// C 4645's `f->output_data.xp->edit_widget` and C 4669's `FRAME_OUTPUT_DATA (f)` are C's own
/// `#define`s for the per-arm member, spelled here through the mirrors' `FRAME_X_OUTPUT!` /
/// `FRAME_OUTPUT_DATA!` (whose expansions are the `.x`/`.pgtk` members) and the file's per-arm
/// `xp_output` alias, so both lines have one spelling in both faces; the alias cast is what makes
/// the `c_void`-typed member C 35/38's `#define` yields reachable (measured: two `E0609`s without
/// it, this slice's first arm run).
#[cfg (feature = "use_gtk")]
unsafe fn xg_finish_scroll_bar_creation (f: *mut frame, wscroll: *mut GtkWidget,
					 bar: *mut scroll_bar, scroll_callback: GCallback,
					 end_callback: GCallback,
					 scroll_bar_name: *const c_char)   // C 4596-4686
{
  let webox: *mut GtkWidget = gtk_event_box_new ();                     // C 4603
  /* C 4604's `#ifdef HAVE_GTK3`; its `#endif` is C 4608.  */
  #[cfg (feature = "have_gtk3")]
  let mut foreground_provider: *mut GtkCssProvider;                     // C 4605
  #[cfg (feature = "have_gtk3")]
  let mut background_provider: *mut GtkCssProvider;                     // C 4606

  gtk_widget_set_name (wscroll, scroll_bar_name);                       // C 4609
  /* C 4610's `#ifndef HAVE_GTK3`; its `#endif` is C 4612.  */
  #[cfg (not (feature = "have_gtk3"))]
  { gtk_range_set_update_policy (GTK_RANGE! (wscroll), GTK_UPDATE_CONTINUOUS); }   // C 4611
  g_object_set_data (G_OBJECT! (wscroll), XG_FRAME_DATA, (f as gpointer));   // C 4613

  /* C 4615's `#if defined HAVE_GTK3 && !defined HAVE_PGTK`; its `#endif` is C 4619.  */
  #[cfg (all (feature = "have_gtk3", not (feature = "have_pgtk")))]
  { g_signal_connect! (G_OBJECT! (webox), c"size-allocate".as_ptr (),   // C 4616
		       xg_scroll_bar_size_allocate_cb,                        // C 4617
		       std::ptr::null_mut ()); }                              // C 4618

  /* C 4621's `#if defined HAVE_PGTK || !defined HAVE_GTK3`; its `#endif` is C 4629.  */
  #[cfg (any (feature = "have_pgtk", not (feature = "have_gtk3")))]
  let scroll_id: ptrdiff_t = xg_store_widget_in_map (wscroll);          // C 4622
  #[cfg (any (feature = "have_pgtk", not (feature = "have_gtk3")))]
  { g_signal_connect! (G_OBJECT! (wscroll), c"destroy".as_ptr (),      // C 4624
		       xg_gtk_scroll_destroy,                                 // C 4626
		       (scroll_id as gpointer)); }                            // C 4627

  /* C 4632/4636 pass the *variables* `scroll_callback` and `end_callback`, which this file's
     `g_signal_connect!` macro would wrap a second time in `G_CALLBACK!` - a macro that needs a
     function item, not a `GCallback` value (measured: `E0605`, the `xg_dialog_run` reading in the
     `## Deviations`).  Both calls therefore stand in the macro's own `g_signal_connect_data`
     expansion, handler and all.  */
  g_signal_connect_data (G_OBJECT! (wscroll) as gpointer, c"change-value".as_ptr (),   // C 4630-4631
			 scroll_callback, (bar as gpointer), None,
			 0 as GConnectFlags);                                  // C 4632-4633
  g_signal_connect_data (G_OBJECT! (wscroll) as gpointer,
			 c"button-release-event".as_ptr (),                    // C 4634-4635
			 end_callback, (bar as gpointer), None,
			 0 as GConnectFlags);                                  // C 4636-4637

  /* C 4639-4644's comment, carried as C's own text.  */
  /* C: /* The scroll bar widget does not draw on a window of its own.  Instead
     C:    it draws on the parent window, in this case the edit widget.  So
     C:    whenever the edit widget is cleared, the scroll bar needs to redraw
     C:    also, which causes flicker.  Put an event box between the edit widget
     C:    and the scroll bar, so the scroll bar instead draws itself on the
     C:    event box window.  */  */
  gtk_fixed_put (GTK_FIXED! ((*(FRAME_X_OUTPUT! (f) as *mut xp_output)).edit_widget),   // C 4645
		 webox, -1, -1);
  gtk_container_add (GTK_CONTAINER! (webox), wscroll);                  // C 4646

  xg_set_widget_bg (f, webox, FRAME_BACKGROUND_PIXEL (f));              // C 4648

  /* C 4650-4653's comment, carried as C's own text.  */
  /* C: /* N.B. The event box doesn't become a real X11 window until we ask
     C:    for its XID via GTK_WIDGET_TO_X_WIN.  If the event box is not a
     C:    real X window, it and its scroll-bar child try to draw on the
     C:    Emacs main window, which we draw over using Xlib.  */  */
  gtk_widget_realize (webox);                                           // C 4654
  /* C 4655's `#ifdef HAVE_PGTK` / C 4657's `#elif defined HAVE_GTK3` / C 4660's `#else`: the three
     faces differ in whether the window id is stored (C 4658), discarded (C 4661) or not asked for. */
  #[cfg (feature = "have_pgtk")]
  { gtk_widget_show_all (webox); }                                      // C 4656
  #[cfg (all (feature = "have_gtk3", not (feature = "have_pgtk")))]
  {
    (*bar).x_window = GTK_WIDGET_TO_X_WIN! (webox);                     // C 4658
    gtk_widget_show_all (webox);                                        // C 4659
  }
  #[cfg (not (feature = "have_gtk3"))]
  { GTK_WIDGET_TO_X_WIN! (webox); }                                     // C 4661

  /* Set the cursor to an arrow.  */
  xg_set_cursor (webox, (*FRAME_DISPLAY_INFO! (f)).xg_cursor);          // C 4665

  /* C 4667's `#ifdef HAVE_GTK3`; its `#endif` is C 4681.  */
  #[cfg (feature = "have_gtk3")]
  {
    let ctxt: *mut GtkStyleContext = gtk_widget_get_style_context (wscroll);   // C 4668
    foreground_provider = (*(FRAME_OUTPUT_DATA! (f) as *mut xp_output))   // C 4669
	  .scrollbar_foreground_css_provider;
    background_provider = (*(FRAME_OUTPUT_DATA! (f) as *mut xp_output))   // C 4670
	  .scrollbar_background_css_provider;

    gtk_style_context_add_provider (ctxt, GTK_STYLE_PROVIDER! (foreground_provider),   // C 4672
				    GTK_STYLE_PROVIDER_PRIORITY_USER);          // C 4673
    gtk_style_context_add_provider (ctxt, GTK_STYLE_PROVIDER! (background_provider),   // C 4674
				    GTK_STYLE_PROVIDER_PRIORITY_USER);          // C 4675
    /* C 4677's `#ifndef HAVE_PGTK`; its `#endif` is C 4680.  */
    #[cfg (not (feature = "have_pgtk"))]
    {
      gtk_widget_add_events (webox, GDK_STRUCTURE_MASK);                // C 4678
      gtk_widget_set_double_buffered (wscroll, FALSE);                  // C 4679
    }
  }

  /* C 4683's `#if defined HAVE_PGTK || !defined HAVE_GTK3`; its `#endif` is C 4685.  */
  #[cfg (any (feature = "have_pgtk", not (feature = "have_gtk3")))]
  { (*bar).x_window = scroll_id as Window; }                            // C 4684
}

/* C 4688-4694's comment above the vertical constructor, carried as C's own text, then C 4696-4719.  */

/// C 4696-4719: `void xg_create_scroll_bar (struct frame *f, struct scroll_bar *bar, GCallback
/// scroll_callback, GCallback end_callback, const char *scroll_bar_name)` - the vertical
/// constructor: a fresh adjustment over C 4712's `XG_SB_MIN`/`XG_SB_MAX` range, the scroll bar
/// widget slice 16's `gtk_scrollbar_new!` macro makes for it, C 4717's shared tail (slice 18's
/// `xg_finish_scroll_bar_creation`), and C 4719's `horizontal` marker.  Non-`static`
/// (`gtkutil.h` declares it and `xterm.c` calls it), so `#[unsafe(no_mangle)]` with the C ABI.
/// C 4704/4706's `HAVE_GTK3` pair is the port's `#[cfg]` pair for `vadj` (C 4705/4707 - the same
/// pair slice 16's `update_theme_scrollbar_width` carries), and C 4719's `0` is C's `false`.
/* C: /* Create a scroll bar widget for frame F.  Store the scroll bar
   C:    in BAR.
   C:    SCROLL_CALLBACK is the callback to invoke when the value of the
   C:    bar changes.
   C:    END_CALLBACK is the callback to invoke when scrolling ends.
   C:    SCROLL_BAR_NAME is the name we use for the scroll bar.  Can be used
   C:    to set resources for the widget.  */  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_create_scroll_bar (f: *mut frame, bar: *mut scroll_bar,
					       scroll_callback: GCallback,
					       end_callback: GCallback,
					       scroll_bar_name: *const c_char)   // C 4697-4719
{
  let wscroll: *mut GtkWidget;                                          // C 4703
  /* C 4704's `#ifdef HAVE_GTK3`; its `#else` is C 4706.  */
  #[cfg (feature = "have_gtk3")]
  let vadj: *mut GtkAdjustment;                                         // C 4705
  #[cfg (not (feature = "have_gtk3"))]
  let vadj: *mut GtkObject;                                             // C 4707

  /* C 4710-4711's comment, carried as C's own text.  */
  /* C: /* Page, step increment values are not so important here, they
     C:    will be corrected in x_set_toolkit_scroll_bar_thumb. */  */
  vadj = gtk_adjustment_new (XG_SB_MIN as c_double, XG_SB_MIN as c_double,   // C 4712
			     XG_SB_MAX as c_double, 0.1, 0.1, 0.1);

  wscroll = gtk_scrollbar_new! (GTK_ORIENTATION_VERTICAL, GTK_ADJUSTMENT! (vadj));   // C 4715

  xg_finish_scroll_bar_creation (f, wscroll, bar, scroll_callback,      // C 4717
				 end_callback, scroll_bar_name);        // C 4718
  (*bar).horizontal = false;                                            // C 4719
}

/* C 4722-4726's comment above the horizontal constructor, carried as C's own text, then C 4728-4751.  */

/// C 4728-4751: `void xg_create_horizontal_scroll_bar (struct frame *f, struct scroll_bar *bar,
/// GCallback scroll_callback, GCallback end_callback, const char *scroll_bar_name)` - the
/// horizontal twin of the function above: `YG_SB_MIN`/`YG_SB_MAX` for the range, C 4747's
/// `GTK_ORIENTATION_HORIZONTAL` widget, the same shared tail and C 4751's `horizontal` marker,
/// whose `1` is C's `true`.  Non-`static` as well (`gtkutil.h` 148 declares it).
/* C: /* Create a horizontal scroll bar widget for frame F.  Store the scroll
   C:    bar in BAR.  SCROLL_CALLBACK is the callback to invoke when the value
   C:    of the bar changes.  END_CALLBACK is the callback to invoke when
   C:    scrolling ends.  SCROLL_BAR_NAME is the name we use for the scroll
   C:    bar.  Can be used to set resources for the widget.  */  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_create_horizontal_scroll_bar (f: *mut frame, bar: *mut scroll_bar,
							  scroll_callback: GCallback,
							  end_callback: GCallback,
							  scroll_bar_name: *const c_char)   // C 4729-4751
{
  let wscroll: *mut GtkWidget;                                          // C 4735
  /* C 4736's `#ifdef HAVE_GTK3`; its `#else` is C 4738.  */
  #[cfg (feature = "have_gtk3")]
  let hadj: *mut GtkAdjustment;                                         // C 4737
  #[cfg (not (feature = "have_gtk3"))]
  let hadj: *mut GtkObject;                                             // C 4739

  /* C 4742-4743's comment, carried as C's own text.  */
  /* C: /* Page, step increment values are not so important here, they
     C:    will be corrected in x_set_toolkit_scroll_bar_thumb. */  */
  hadj = gtk_adjustment_new (YG_SB_MIN as c_double, YG_SB_MIN as c_double,   // C 4744
			     YG_SB_MAX as c_double, 0.1, 0.1, 0.1);

  wscroll = gtk_scrollbar_new! (GTK_ORIENTATION_HORIZONTAL, GTK_ADJUSTMENT! (hadj));   // C 4747

  xg_finish_scroll_bar_creation (f, wscroll, bar, scroll_callback,      // C 4749
				 end_callback, scroll_bar_name);        // C 4750
  (*bar).horizontal = true;                                             // C 4751
}

/* C 4754's comment above the removal hook, carried as C's own text, then C 4756-4767.  */

/// C 4756-4767: `void xg_remove_scroll_bar (struct frame *f, ptrdiff_t scrollbar_id)` - take the
/// widget out of slice 15's map (the id is the index in the map face and the window id in the GTK3
/// one, which is why C hands `FRAME_X_DISPLAY (f)` to it), destroy it together with the event box
/// slice 18 wrapped it in, and mark the frame garbaged.  Non-`static` (`gtkutil.h` 152 declares it
/// and `xterm.c`'s scroll-bar code calls it), so `#[unsafe(no_mangle)]`.
/* C: /* Remove the scroll bar represented by SCROLLBAR_ID from the frame F.  */  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_remove_scroll_bar (f: *mut frame, scrollbar_id: ptrdiff_t)   // C 4757-4767
{
  let w: *mut GtkWidget = xg_get_widget_from_map (scrollbar_id,         // C 4759
						  FRAME_X_DISPLAY! (f));       // C 4760
  if ! w.is_null ()                                                     // C 4761
    {
      let wparent: *mut GtkWidget = gtk_widget_get_parent (w);          // C 4763
      gtk_widget_destroy (w);                                           // C 4764
      gtk_widget_destroy (wparent);                                     // C 4765
      SET_FRAME_GARBAGED! (f);                                          // C 4766
    }
}

/* ----------------------------------------------------------------------------------------------
   The three names `xg_update_scrollbar_pos` needs and no mirror in the unit's include graph
   carries.

   Each one is a *function* whose home is a mirror, but another unit that `include!`s it declares
   its own copy, so the copy has to stand here instead (Owed 10/Owed 12/Owed 18's class):
   `gtk_widget_queue_allocate` (gtk/gtkwidget.h, C 4830) is `src/pgtkterm.rs` 4452's,
   `XLowerWindow` (X11/Xlib.h, C 4856) is `src/xwidget.rs` 6443's, and `x_clear_area` (xterm.h
   1798, C 4842) is `src/xfns.rs` 2180's.  The gates are the folds C's own uses sit in - C 4825's
   `!pgtk && gtk3` for the first, C 4841/4854's `#ifndef HAVE_PGTK` for the other two - and
   `pgtk_clear_area` (C 4844's `#else`) arrives from `include/pgtkterm.rs` 686 as it should.
   **No GTK tree exists on this machine**, so the first prototype is UNVERIFIED; the two X11 ones
   are the same declarations those units already carry.
   ---------------------------------------------------------------------------------------------- */
/// C: gtk/gtkwidget.h: `void gtk_widget_queue_allocate (GtkWidget *widget);` - C 4830's call, the
/// re-layout the GTK 3.20 arm asks for after the resize.  **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", feature = "have_gtk3", not (feature = "have_pgtk")))]
unsafe extern "C" {
  pub fn gtk_widget_queue_allocate (widget: *mut GtkWidget);
}
/// C: Xlib.h 3419: `extern int XLowerWindow (Display *display, Window w);` - C 4856's lowering of
/// the event box's window so it hides no child frame.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" {
  pub fn XLowerWindow (display: *mut Display, w: Window) -> c_int;
}
/// C: xterm.h 1798: `extern void x_clear_area (struct frame *f, int, int, int, int);` - C 4842's
/// clear under the scroll bar's old position.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" {
  pub fn x_clear_area (f: *mut frame, x: c_int, y: c_int, w: c_int, h: c_int);
}

/* C 4770-4773's comment above the vertical position updater, carried as C's own text, then
   C 4775-4873.  */

/// C 4775-4873: `void xg_update_scrollbar_pos (struct frame *f, ptrdiff_t scrollbar_id, int top,
/// int left, int width, int height)` - the vertical scroll bar's position/resize hook: take the
/// widget from slice 15's map, scale the four pixel arguments down to GTK's units (C 4795-4798),
/// read the box's old position and size out of its fixed container (C 4801-4807), move and resize it
/// (C 4810-4823), hide both widgets instead when the height is under the theme's
/// `min-slider-length` (C 4812-4819), clear under the old position in the other axis' API
/// (C 4836-4846), lower the box's window so it obscures no child frame (C 4848-4860), sync
/// (C 4862-4870) and mark the frame garbaged with the mouse face cancelled (C 4871-4872).  Non-
/// `static` (`gtkutil.h` 155 declares it and `xterm.c`'s scroll-bar code calls it), so
/// `#[unsafe(no_mangle)]` with the C ABI.  C 4789/4825/4841/4854/4866's five folds are the port's
/// `#[cfg]`s (the first pair asks for X11's `GdkWindow` and the 3.20 re-layout, the last three pick
/// the X11 or the pgtk API), and C 4787's `f->output_data.xp->edit_widget` is the
/// `FRAME_X_OUTPUT!`/`xp_output` spelling slice 18 established.  C 4795-4798's four `/=` writes are
/// why the four parameters are `mut` in the port (the `xg_frame_set_char_size` shape at C 1176), and
/// C 4792/4801's uninitialised locals are the port's zeroed values (PORTING.md 1.5 - the first arm
/// run measured four `E0384`s and one `E0381` without them, in the two faces whose typeck reaches
/// this far).
/* C: /* Update the position of the vertical scroll bar represented by SCROLLBAR_ID
   C:    in frame F.
   C:    TOP/LEFT are the new pixel positions where the bar shall appear.
   C:    WIDTH, HEIGHT is the size in pixels the bar shall have.  */  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_update_scrollbar_pos (f: *mut frame, scrollbar_id: ptrdiff_t,
						  mut top: c_int, mut left: c_int,
						  mut width: c_int, mut height: c_int)   // C 4776-4873
{
  let wscroll: *mut GtkWidget = xg_get_widget_from_map (scrollbar_id,   // C 4783
							FRAME_X_DISPLAY! (f));   // C 4784
  if ! wscroll.is_null ()                                               // C 4785
    {
      let wfixed: *mut GtkWidget
	= (*(FRAME_X_OUTPUT! (f) as *mut xp_output)).edit_widget;      // C 4787
      let wparent: *mut GtkWidget = gtk_widget_get_parent (wscroll);    // C 4788
      /* C 4789's `#if !defined HAVE_PGTK && defined HAVE_GTK3`; its `#endif` is C 4791.  */
      #[cfg (all (not (feature = "have_pgtk"), feature = "have_gtk3"))]
      let wdesc: *mut GdkWindow = gtk_widget_get_window (wparent);      // C 4790
      /* C 4792's `gint msl;` is written by C 4811's style read and read at C 4812; the port
	 zeroes it (PORTING.md 1.5, the `xg_frame_set_char_size` shape below).  */
      let mut msl: gint = 0;                                            // C 4792
      let scale: c_int = xg_get_scale (f);                              // C 4793

      top /= scale;                                                     // C 4795
      left /= scale;                                                    // C 4796
      height /= scale;                                                  // C 4797
      width /= scale;                                                   // C 4798

      /* Clear out old position.  */
      let mut oldx: c_int = -1;                                         // C 4801
      let mut oldy: c_int = -1;
      /* C 4801's `int oldw, oldh;` are uninitialised there and written only inside C 4802's `if`;
	 C 4836's test is what makes the read safe, which Rust cannot see, so the port zeroes them
	 (PORTING.md 1.5 - the values are only ever read on the path that wrote them).  */
      let mut oldw: c_int = 0;
      let mut oldh: c_int = 0;
      if gtk_widget_get_parent (wparent) == wfixed                       // C 4802
	{
	  gtk_container_child_get (GTK_CONTAINER! (wfixed), wparent,      // C 4804
				   c"x".as_ptr (), (&raw mut oldx),    // C 4805
				   c"y".as_ptr (), (&raw mut oldy),
				   std::ptr::null::<c_char> ());
	  gtk_widget_get_size_request (wscroll, (&raw mut oldw), (&raw mut oldh));   // C 4806
	}

      /* Move and resize to new values.  */
      gtk_fixed_move (GTK_FIXED! (wfixed), wparent, left, top);          // C 4810
      gtk_widget_style_get (wscroll, c"min-slider-length".as_ptr (), (&raw mut msl),   // C 4811
			    std::ptr::null::<c_char> ());
      let hidden: bool = height < msl;                                  // C 4812
      if hidden                                                         // C 4813
	{
	  /* C 4815-4816's comment, carried as C's own text.  */
	  /* C: /* No room.  Hide scroll bar as some themes output a warning if
	     C:    the height is less than the min size.  */  */
	  gtk_widget_hide (wparent);                                     // C 4817
	  gtk_widget_hide (wscroll);                                     // C 4818
	}
      else
	{
	  gtk_widget_show_all (wparent);                                 // C 4822
	  gtk_widget_set_size_request (wscroll, width, height);          // C 4823

	  /* C 4825's `#if !defined HAVE_PGTK && defined HAVE_GTK3`; its `#endif` is C 4833.  */
	  #[cfg (all (not (feature = "have_pgtk"), feature = "have_gtk3"))]
	  {
	    if ! wdesc.is_null ()                                        // C 4826
	      {
		gdk_window_move_resize (wdesc, left, top, width, height);   // C 4828
		/* C 4829's `#if GTK_CHECK_VERSION (3, 20, 0)`; its `#endif` is C 4831.  */
		#[cfg (feature = "gtk_check_version_ge_3_20")]
		{ gtk_widget_queue_allocate (wparent); }                 // C 4830
	      }
	  }
	}

      if oldx != -1 && oldw > 0 && oldh > 0                              // C 4836
	{
	  /* Clear under old scroll bar position.  */
	  oldw += (scale - 1) * oldw;                                    // C 4839
	  oldx -= (scale - 1) * oldw;                                    // C 4840
	  /* C 4841's `#ifndef HAVE_PGTK`; its `#else` is C 4843.  */
	  #[cfg (not (feature = "have_pgtk"))]
	  { x_clear_area (f, oldx, oldy, oldw, oldh); }                  // C 4842
	  #[cfg (feature = "have_pgtk")]
	  { pgtk_clear_area (f, oldx, oldy, oldw, oldh); }               // C 4844
	}

      if ! hidden                                                        // C 4848
	{
	  let scrollbar: *mut GtkWidget
	    = xg_get_widget_from_map (scrollbar_id,                      // C 4850
				      FRAME_X_DISPLAY! (f));             // C 4851
	  let webox: *mut GtkWidget = gtk_widget_get_parent (scrollbar);    // C 4852

	  /* C 4854's `#ifndef HAVE_PGTK`; its `#else` is C 4857.  */
	  #[cfg (not (feature = "have_pgtk"))]
	  {
	    /* Don't obscure any child frames.  */
	    XLowerWindow (FRAME_X_DISPLAY! (f), GTK_WIDGET_TO_X_WIN! (webox));   // C 4856
	  }
	  #[cfg (feature = "have_pgtk")]
	  { gdk_window_lower (gtk_widget_get_window (webox)); }         // C 4858
	}

      /* C 4862-4864's comment, carried as C's own text.  */
      /* C: /* GTK does not redraw until the main loop is entered again, but
	 C:    if there are no X events pending we will not enter it.  So we sync
	 C:    here to get some events.  */  */

      /* C 4866's `#ifndef HAVE_PGTK`; its `#else` is C 4868.  */
      #[cfg (not (feature = "have_pgtk"))]
      { XSync (FRAME_X_DISPLAY! (f), False); }                          // C 4867
      #[cfg (feature = "have_pgtk")]
      { gdk_flush (); }                                                 // C 4869
      SET_FRAME_GARBAGED! (f);                                          // C 4871
      cancel_mouse_face (f);                                            // C 4872
    }
}

/* C 4877-4880's comment above the horizontal position updater, carried as C's own text, then
   C 4882-4974.  */

/// C 4882-4974: `void xg_update_horizontal_scrollbar_pos (struct frame *f, ptrdiff_t scrollbar_id,
/// int top, int left, int width, int height)` - slice 20's twin for the horizontal bar, and C's own
/// text differs from the vertical one in four places the port keeps: the hide test is C 4920's
/// `msl > width` (the vertical one stores `height < msl` in a local because C 4848 reads it again),
/// C 4942-4948's clear has its comment *inside* a brace-less `if` and does not rescale the old
/// width, and C 4954-4965's lowering block and C 4967-4971's sync are unconditional here (the
/// vertical one lowers inside `if (!hidden)`).  Non-`static` (`gtkutil.h` 152-155's pair declares
/// both updaters and `xterm.c`'s scroll-bar code calls them), so `#[unsafe(no_mangle)]`.  The five
/// folds, the `mut` parameters, the zeroed locals and the `FRAME_X_OUTPUT!`/`xp_output` spelling of
/// C 4895 are slice 20's (see its note; the first arm run measured the same four `E0384`s and one
/// `E0381` there).
/* C: /* Update the position of the horizontal scroll bar represented by SCROLLBAR_ID
   C:    in frame F.
   C:    TOP/LEFT are the new pixel positions where the bar shall appear.
   C:    WIDTH, HEIGHT is the size in pixels the bar shall have.  */  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_update_horizontal_scrollbar_pos (f: *mut frame,
							     scrollbar_id: ptrdiff_t,
							     mut top: c_int, mut left: c_int,
							     mut width: c_int,
							     mut height: c_int)   // C 4883-4974
{
  let wscroll: *mut GtkWidget = xg_get_widget_from_map (scrollbar_id,   // C 4890
							FRAME_X_DISPLAY! (f));   // C 4891

  if ! wscroll.is_null ()                                               // C 4893
    {
      let wfixed: *mut GtkWidget
	= (*(FRAME_X_OUTPUT! (f) as *mut xp_output)).edit_widget;      // C 4895
      let wparent: *mut GtkWidget = gtk_widget_get_parent (wscroll);    // C 4896
      /* C 4897's `#if !defined HAVE_PGTK && defined HAVE_GTK3`; its `#endif` is C 4899.  */
      #[cfg (all (not (feature = "have_pgtk"), feature = "have_gtk3"))]
      let wdesc: *mut GdkWindow = gtk_widget_get_window (wparent);      // C 4898
      let mut msl: gint = 0;                                            // C 4900
      let scale: c_int = xg_get_scale (f);                              // C 4901

      top /= scale;                                                     // C 4903
      left /= scale;                                                    // C 4904
      height /= scale;                                                  // C 4905
      width /= scale;                                                   // C 4906

      /* Clear out old position.  */
      let mut oldx: c_int = -1;                                         // C 4909
      let mut oldy: c_int = -1;
      let mut oldw: c_int = 0;                                          // C 4909 (`oldw`, zeroed)
      let mut oldh: c_int = 0;
      if gtk_widget_get_parent (wparent) == wfixed                       // C 4910
	{
	  gtk_container_child_get (GTK_CONTAINER! (wfixed), wparent,      // C 4912
				   c"x".as_ptr (), (&raw mut oldx),    // C 4913
				   c"y".as_ptr (), (&raw mut oldy),
				   std::ptr::null::<c_char> ());
	  gtk_widget_get_size_request (wscroll, (&raw mut oldw), (&raw mut oldh));   // C 4914
	}

      /* Move and resize to new values.  */
      gtk_fixed_move (GTK_FIXED! (wfixed), wparent, left, top);          // C 4918
      gtk_widget_style_get (wscroll, c"min-slider-length".as_ptr (), (&raw mut msl),   // C 4919
			    std::ptr::null::<c_char> ());
      if msl > width                                                     // C 4920
	{
	  /* C 4922-4923's comment, carried as C's own text.  */
	  /* C: /* No room.  Hide scroll bar as some themes output a warning if
	     C:    the width is less than the min size.  */  */
	  gtk_widget_hide (wparent);                                     // C 4924
	  gtk_widget_hide (wscroll);                                     // C 4925
	}
      else
	{
	  gtk_widget_show_all (wparent);                                 // C 4929
	  gtk_widget_set_size_request (wscroll, width, height);          // C 4930

	  /* C 4932's `#if !defined HAVE_PGTK && defined HAVE_GTK3`; its `#endif` is C 4940.  */
	  #[cfg (all (not (feature = "have_pgtk"), feature = "have_gtk3"))]
	  {
	    if ! wdesc.is_null ()                                        // C 4933
	      {
		gdk_window_move_resize (wdesc, left, top, width, height);   // C 4935
		/* C 4936's `#if GTK_CHECK_VERSION (3, 20, 0)`; its `#endif` is C 4938.  */
		#[cfg (feature = "gtk_check_version_ge_3_20")]
		{ gtk_widget_queue_allocate (wparent); }                 // C 4937
	      }
	  }
	}
      if oldx != -1 && oldw > 0 && oldh > 0                              // C 4942
	{
	  /* Clear under old scroll bar position.  */                    // C 4943
	  /* C 4944's `#ifndef HAVE_PGTK`; its `#else` is C 4946.  */
	  #[cfg (not (feature = "have_pgtk"))]
	  { x_clear_area (f, oldx, oldy, oldw, oldh); }                  // C 4945
	  #[cfg (feature = "have_pgtk")]
	  { pgtk_clear_area (f, oldx, oldy, oldw, oldh); }               // C 4947
	}

      /* C 4950-4952's comment, carried as C's own text.  */
      /* C: /* GTK does not redraw until the main loop is entered again, but
	 C:    if there are no X events pending we will not enter it.  So we sync
	 C:    here to get some events.  */  */

      {
	let scrollbar: *mut GtkWidget                                  // C 4955
	  = xg_get_widget_from_map (scrollbar_id,                      // C 4956
				    FRAME_X_DISPLAY! (f));
	let webox: *mut GtkWidget = gtk_widget_get_parent (scrollbar);    // C 4957

	/* C 4959's `#ifndef HAVE_PGTK`; its `#else` is C 4962.  */
	#[cfg (not (feature = "have_pgtk"))]
	{
	  /* Don't obscure any child frames.  */
	  XLowerWindow (FRAME_X_DISPLAY! (f), GTK_WIDGET_TO_X_WIN! (webox));   // C 4961
	}
	#[cfg (feature = "have_pgtk")]
	{ gdk_window_lower (gtk_widget_get_window (webox)); }          // C 4963
      }

      /* C 4967's `#ifndef HAVE_PGTK`; its `#else` is C 4969.  */
      #[cfg (not (feature = "have_pgtk"))]
      { XSync (FRAME_X_DISPLAY! (f), False); }                          // C 4968
      #[cfg (feature = "have_pgtk")]
      { gdk_flush (); }                                                 // C 4970
      SET_FRAME_GARBAGED! (f);                                          // C 4972
      cancel_mouse_face (f);                                            // C 4973
    }
}

/* C 4978's comment above the range-value reader, carried as C's own text, then C 4980-4984.  */

/// C 4980-4984: `static int int_gtk_range_get_value (GtkRange *range)` - `gtk_range_get_value`
/// returns `gdouble`, and this helper is C's truncation to `int` (its callers are C 5053/5061 and
/// C 5054's comparison, all of them `int`).  C `static`, so a plain `unsafe fn` (PORTING.md 0.2),
/// and C 4983's implicit narrowing is the port's explicit `as c_int`.
/* C: /* Get the current value of the range, truncated to an integer.  */  */
#[cfg (feature = "use_gtk")]
unsafe fn int_gtk_range_get_value (range: *mut GtkRange) -> c_int   // C 4981-4984
{
  return gtk_range_get_value (range) as c_int;                          // C 4983
}

/* C 4987-4988's comment above the vertical thumb setter, carried as C's own text, then C 4990-5073.  */

/// C 4990-5073: `void xg_set_toolkit_scroll_bar_thumb (struct scroll_bar *bar, int portion, int
/// position, int whole)` - put the vertical bar's thumb where the window's visible portion says it
/// belongs: the adjustment behind the range (C 5011), C 5013-5023's `scroll-bar-adjust-thumb-portion`
/// substitution of the line count for the real portion, the fraction of the whole the thumb shows
/// and sits at (C 5025-5031), the two `clip_to_bounds` calls that turn those fractions into the
/// adjustment's own range (C 5033-5034), the step size C 5037 derives from the frame's line count,
/// C 5039-5051's page/step writes when either changed, and C 5053-5071's guarded value write under
/// the `xg_ignore_gtk_scrollbar` flag.  Non-`static` (`gtkutil.h` 158 declares it and `xterm.c`'s
/// scroll-bar code calls it), so `#[unsafe(no_mangle)]` with the C ABI.
///
/// C 4992-4994's `portion` and `whole` are written by C 5018/5022, so they are `mut` in the port
/// (slice 20's shape); `position` is only read.  C 5004-5009's locals are C's uninitialised
/// declarations (every path assigns them before the read), and C 4997/5029/5030/5034/5037/5039/5042/
/// 5045/5046/5048/5062's implicit conversions (`Window`-to-`ptrdiff_t`, `int`-to-`gdouble`,
/// `gdouble`-to-`int`) are the port's explicit casts at the same places - the first of them
/// measured: the map call's GTK2/GTK3 arms both take `ptrdiff_t` where `bar->x_window` is a `Window`
/// (`c_ulong` under X11, `c_int` under pgtk), so every arm read one `E0308` without it.  C 5026's
/// comma expression is the port's two statements in C's order.
/* C: /* Set the thumb size and position of scroll bar BAR.  We are currently
   C:    displaying PORTION out of a whole WHOLE, and our position POSITION.  */  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_set_toolkit_scroll_bar_thumb (bar: *mut scroll_bar,
							  mut portion: c_int,
							  position: c_int,
							  mut whole: c_int)   // C 4991-5073
{
  let f: *mut frame = XFRAME (WINDOW_FRAME (XWINDOW ((*bar).window)));   // C 4996
  let wscroll: *mut GtkWidget
    = xg_get_widget_from_map ((*bar).x_window as ptrdiff_t,            // C 4997
			      FRAME_X_DISPLAY! (f));            // C 4998

  if ! wscroll.is_null () && (*bar).dragging == -1                       // C 5001
    {
      let adj: *mut GtkAdjustment;                                       // C 5003
      let mut shown: c_double;                                           // C 5004
      let mut top: c_double;                                             // C 5005
      let mut size: c_int;                                               // C 5006
      let mut value: c_int;
      let old_size: c_int;                                               // C 5007
      let new_step: c_int;                                               // C 5008
      let mut changed: bool = false;                                     // C 5009

      adj = gtk_range_get_adjustment (GTK_RANGE! (wscroll));             // C 5011

      if scroll_bar_adjust_thumb_portion_p                               // C 5013
	{
	  /* C 5015-5017's comment, carried as C's own text.  */
	  /* C: /* We do the same as for MOTIF in xterm.c, use 30 chars per
	     C:    line rather than the real portion value.  This makes the
	     C:    thumb less likely to resize and that looks better.  */  */
	  portion = WINDOW_TOTAL_LINES (XWINDOW ((*bar).window)) * 30;      // C 5018

	  /* C 5020-5021's comment, carried as C's own text.  */
	  /* C: /* When the thumb is at the bottom, position == whole.
	     C:    So we need to increase `whole' to make space for the thumb.  */  */
	  whole += portion;                                                 // C 5022
	}

      if whole <= 0                                                      // C 5025
	{ top = 0.0; shown = 1.0; }                                      // C 5026
      else
	{
	  top = position as c_double / whole as c_double;                 // C 5029
	  shown = portion as c_double / whole as c_double;                // C 5030
	}

      size = clip_to_bounds (1, (shown * XG_SB_RANGE as c_double) as ptrdiff_t,   // C 5033
			     XG_SB_RANGE as ptrdiff_t) as c_int;
      value = clip_to_bounds (XG_SB_MIN as ptrdiff_t,                     // C 5034
			      (top * XG_SB_RANGE as c_double) as ptrdiff_t,
			      (XG_SB_MAX - size) as ptrdiff_t) as c_int;

      /* Assume all lines are of equal size.  */
      new_step = size / max (1, FRAME_LINES (f));                         // C 5037

      old_size = gtk_adjustment_get_page_size (adj) as c_int;              // C 5039
      if old_size != size                                                 // C 5040
	{
	  let old_step: c_int
	    = gtk_adjustment_get_step_increment (adj) as c_int;             // C 5042
	  if old_step != new_step                                           // C 5043
	    {
	      gtk_adjustment_set_page_size (adj, size as c_double);        // C 5045
	      gtk_adjustment_set_step_increment (adj, new_step as c_double);   // C 5046
	      /* Assume a page increment is about 95% of the page size  */
	      gtk_adjustment_set_page_increment (adj, (size - size / 20) as c_double);   // C 5048
	      changed = true;                                              // C 5049
	    }
	}

      if changed || int_gtk_range_get_value (GTK_RANGE! (wscroll)) != value   // C 5053
	{
	  block_input ();                                                // C 5055

	  /* C 5057-5058's comment, carried as C's own text.  */
	  /* C: /* gtk_range_set_value invokes the callback.  Set
	     C:    ignore_gtk_scrollbar to make the callback do nothing  */  */
	  xg_ignore_gtk_scrollbar = true;                                // C 5059

	  /* C 5063's `#if ! GTK_CHECK_VERSION (3, 18, 0)` attaches a second condition to the `if` of
	     C 5061 (`else if`), and Rust cannot put an attribute on an `else` - so the group is the
	     port's `#[cfg]` pair, one copy of C 5061-5062 per face, and the face under the gate keeps
	     C's `else if` (a second test is *not* the same program: C evaluates the range once).  */
	  #[cfg (feature = "gtk_check_version_ge_3_18")]
	  {
	    if int_gtk_range_get_value (GTK_RANGE! (wscroll)) != value    // C 5061
	      { gtk_range_set_value (GTK_RANGE! (wscroll), value as c_double); }   // C 5062
	  }
	  #[cfg (not (feature = "gtk_check_version_ge_3_18"))]
	  {
	    if int_gtk_range_get_value (GTK_RANGE! (wscroll)) != value    // C 5061
	      { gtk_range_set_value (GTK_RANGE! (wscroll), value as c_double); }   // C 5062
	    else if changed                                             // C 5064
	      { gtk_adjustment_changed (adj); }                          // C 5065
	  }

	  xg_ignore_gtk_scrollbar = false;                               // C 5068

	  unblock_input ();                                              // C 5070
	}
    }
}

/* C 5075-5077's comment above the horizontal thumb setter, carried as C's own text, then
   C 5078-5109.  */

/// C 5078-5109: `void xg_set_toolkit_horizontal_scroll_bar_thumb (struct scroll_bar *bar, int
/// portion, int position, int whole)` - the horizontal twin, and a much shorter one than C
/// 4990-5073: C 5091-5094 clamp the four numbers (`lower`, `upper`, `pagesize`, `value`) with
/// `max`/`min`, C 5097-5098 fix the two increments at 4 and 1, and C 5102-5104 hands all six to
/// `gtk_adjustment_configure` in one call.  Its three parameters are only read (no `mut`), the
/// `Window`-to-`ptrdiff_t` conversion of C 5085 is slice 22's explicit cast, and C 5102-5104's six
/// `(gdouble)` casts are the port's `as c_double`.  C 5105's `#if ! GTK_CHECK_VERSION (3, 18, 0)`
/// is the `gtk_check_version_ge_3_18` gate slice 22 registered (the same API) - a plain `#[cfg]`
/// pair here, because C's `gtk_adjustment_changed` is a statement of its own and not an `else`.
/// Non-`static` (`gtkutil.h` 159 declares it and `xterm.c`'s scroll-bar code calls it), so
/// `#[unsafe(no_mangle)]` with the C ABI.
/* C: /* Set the thumb size and position of horizontal scroll bar BAR.  We are
   C:    currently displaying PORTION out of a whole WHOLE, and our position
   C:    POSITION.  */  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_set_toolkit_horizontal_scroll_bar_thumb (bar: *mut scroll_bar,
								     portion: c_int,
								     position: c_int,
								     whole: c_int)   // C 5079-5109
{
  let f: *mut frame = XFRAME (WINDOW_FRAME (XWINDOW ((*bar).window)));   // C 5084
  let wscroll: *mut GtkWidget
    = xg_get_widget_from_map ((*bar).x_window as ptrdiff_t,            // C 5085
			      FRAME_X_DISPLAY! (f));            // C 5086

  if ! wscroll.is_null () && (*bar).dragging == -1                       // C 5088
    {
      let adj: *mut GtkAdjustment;                                       // C 5090
      let lower: c_int = 0;                                              // C 5091
      let upper: c_int = max (whole - 1, 0);                             // C 5092
      let pagesize: c_int = min (upper, max (portion, 0));               // C 5093
      let value: c_int = max (0, min (position, upper - pagesize));      // C 5094
      /* C 5095-5096's comment, carried as C's own text.  */
      /* C: /* These should be set to something more <portion, whole>
	 C:	 related.  */  */
      let page_increment: c_int = 4;                                     // C 5097
      let step_increment: c_int = 1;                                     // C 5098

      block_input ();                                                    // C 5100
      adj = gtk_range_get_adjustment (GTK_RANGE! (wscroll));             // C 5101
      gtk_adjustment_configure (adj, value as c_double, lower as c_double,   // C 5102
				upper as c_double, step_increment as c_double,   // C 5103
				page_increment as c_double, pagesize as c_double);   // C 5104
      /* C 5105's `#if ! GTK_CHECK_VERSION (3, 18, 0)`.  */
      #[cfg (not (feature = "gtk_check_version_ge_3_18"))]
      { gtk_adjustment_changed (adj); }                                  // C 5106
      unblock_input ();                                                  // C 5108
    }
}

/* ----------------------------------------------------------------------------------------------
   The two X11 records and the three XInput2 enumerators `xg_event_is_for_scrollbar` needs and no
   mirror in the unit's include graph carries.

   `event->xgeneric` is Xlib's `XGenericEvent` (`Xlib.h` 945-952, the head of the
   `XGenericEventCookie` slice 14 already carries in this unit), and `Xlib.h` **is** on this
   machine: the record's three members this file reads sit at the offsets the cookie's measured
   56-byte record already fixes (`extension`@32, `evtype`@36), so the size assertion below is that
   reading extended by the header's own two fields.  The three `XI_*` enumerators are XInput2's,
   which is **not** on this machine: they carry `src/xterm.rs` 957-961's reading and its citation
   (XI2.h 194-196), the same values that unit's copy states.
   ---------------------------------------------------------------------------------------------- */
/// C: Xlib.h 945-952: `typedef struct { int type; unsigned long serial; Bool send_event; Display
/// *display; int extension; int evtype; } XGenericEvent;` - the record C 5127-5129 reads
/// `extension` and `evtype` from.  `type`/`serial`/`send_event`/`display` repeat the head slice 14's
/// `XGenericEventCookie` asserts (`evtype`@36 there), so this record is the same head without the
/// cookie and the data pointer: size 40, `extension`@32, `evtype`@36.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct XGenericEvent
{
  pub r#type: c_int,               // Xlib.h: `int type;`
  pub serial: c_ulong,             // Xlib.h: `unsigned long serial;`
  pub send_event: Bool,            // Xlib.h: `Bool send_event;`
  pub display: *mut Display,       // Xlib.h: `Display *display;`
  pub extension: c_int,            // Xlib.h: `int extension;`
  pub evtype: c_int,               // Xlib.h: `int evtype;`
}
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::size_of::<XGenericEvent> () == 40);
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::offset_of! (XGenericEvent, extension) == 32);
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::offset_of! (XGenericEvent, evtype) == 36);
/// C: XI2.h 194-196 (through `src/xterm.rs` 957-961, whose unit carries its own copy): the three
/// XInput2 event types C 5129/5170-5172 and their siblings test.  **XInput2.h is not on this
/// machine**, so the values are that unit's reading; the placeholders elsewhere in this file for
/// the same header follow it too.
#[cfg (all (feature = "use_gtk", feature = "have_xinput2"))]
pub const XI_ButtonPress: c_int = 4;           // XI2.h 194
#[cfg (all (feature = "use_gtk", feature = "have_xinput2"))]
pub const XI_ButtonRelease: c_int = 5;         // XI2.h 195
#[cfg (all (feature = "use_gtk", feature = "have_xinput2"))]
pub const XI_Motion: c_int = 6;                // XI2.h 196

/* C 5112-5115's comment above the predicate, carried as C's own text, then C 5117-5193.  */

/// C 5117-5193: `bool xg_event_is_for_scrollbar (struct frame *f, const EVENT *event, bool
/// for_valuator)` - decide whether the button event in `event` belongs to a scroll bar: C 5123-5142's
/// press test (XInput2's `XI_ButtonPress`, or X11's `ButtonPress`, or the pgtk face's
/// `GDK_BUTTON_PRESS`), C 5143-5164's "did it happen outside the frame's edit widget?" check through
/// the pointer's current window, and C 5165-5191's release/motion arm, which answers with the widget
/// that holds the grab.  Non-`static` (`gtkutil.h` 163 declares it and `xterm.c` calls it), so
/// `#[unsafe(no_mangle)]` with the C ABI.
///
/// **Both of C's folds split inside the `if` condition** (C 5123's `#ifdef HAVE_XINPUT2` and
/// C 5165's), which this file's `## Deviations` 17 calls an arm chooser: the port keeps C's `if`
/// text and both bodies once and puts each face's term in a `let` (`press_p`, `move_p`, the
/// `take_body`/`frame_p` shape).  The `EVENT` parameter is the file's per-face alias, so C's
/// `event->type`/`xgeneric`/`xbutton` reads are the X11 records' members through the same casts
/// slice 14 used, while the pgtk face reads the mirror's `GdkEvent` union.  **C itself is only
/// valid in the XInput2 face for a non-pgtk build**: C 5125/5128's `FRAME_DISPLAY_INFO (f)` is
/// `x_display_info` there, whose `supports_xi2`/`xi2_opcode` (`include/xterm.rs` 687/691)
/// `pgtk_display_info` does not have (pgtkterm.h mentions no `xi2` at all), which is exactly what
/// the out-of-tree pgtk probe reads two `E0609`s for.
/* C: /* Return true if EVENT is for a scroll bar in frame F.
   C:    When the same X window is used for several Gtk+ widgets, we cannot
   C:    say for sure based on the X window alone if an event is for the
   C:    frame.  This function does additional checks.  */  */
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_event_is_for_scrollbar (f: *mut frame, event: *const EVENT,
						    for_valuator: bool) -> bool   // C 5118-5193
{
  /* C 5131/5137/5173/5179/5180's `ButtonPress`/`ButtonRelease`/`MotionNotify` are X11/X.h's, and
     `include/xlib.rs` 61's `x11_constants` module carries all three (its 115/325/330) - but a
     module's items are not in scope unqualified, so the three names come in here (the
     `src/xterm.rs` 13920 `use x11_constants::None;` shape; that unit's own note at 4255, "the
     mirror's `x11_constants` module does not carry yet", is stale - the rows are there - and this
     slice is that note's counterexample).  A `use` is not a C statement.  */
  use x11_constants::{ButtonPress, ButtonRelease, MotionNotify};

  let mut retval: bool = false;                                         // C 5121

  /* C 5123's `#ifdef HAVE_XINPUT2` and C 5135's `#else` pick the press test; C 5142's `#endif`
     closes the pair.  */
  #[cfg (feature = "have_xinput2")]
  let xev: *mut XIDeviceEvent
    = (*(event as *const XGenericEventCookie)).data as *mut XIDeviceEvent;   // C 5124
  #[cfg (feature = "have_xinput2")]
  let press_p: bool = ! f.is_null ()                                    // C 5125
    && ((*FRAME_DISPLAY_INFO! (f)).supports_xi2
	&& (*(event as *const XGenericEventCookie)).r#type == GenericEvent   // C 5126
	&& ((*(event as *const XGenericEvent)).extension
	    == (*FRAME_DISPLAY_INFO! (f)).xi2_opcode)                    // C 5127-5128
	&& ((*(event as *const XGenericEvent)).evtype == XI_ButtonPress     // C 5129
	    && (*xev).detail < 4)                                        // C 5130
	|| ((*(event as *const XButtonEvent)).r#type == ButtonPress        // C 5131
	    && (*(event as *const XButtonEvent)).button < 4)             // C 5132
	|| for_valuator);                                               // C 5133
  #[cfg (all (not (feature = "have_xinput2"), not (feature = "have_pgtk")))]
  let press_p: bool = ! f.is_null ()                                    // C 5135
    && (*(event as *const XButtonEvent)).r#type == ButtonPress          // C 5137
    && (*(event as *const XButtonEvent)).button < 4;
  #[cfg (all (not (feature = "have_xinput2"), feature = "have_pgtk"))]
  let press_p: bool = ! f.is_null ()                                    // C 5135
    && (*event).r#type == GDK_BUTTON_PRESS                              // C 5139
    && (*event).button.button < 4;

  #[cfg (feature = "have_xinput2")]
  let move_p: bool = ! f.is_null ()                                     // C 5166
    && ((*FRAME_DISPLAY_INFO! (f)).supports_xi2
	&& (*(event as *const XGenericEventCookie)).r#type == GenericEvent   // C 5167
	&& ((*(event as *const XGenericEvent)).extension
	    == (*FRAME_DISPLAY_INFO! (f)).xi2_opcode)                    // C 5168-5169
	&& (((*(event as *const XGenericEvent)).evtype == XI_ButtonRelease   // C 5170
	     && (*xev).detail < 4)                                       // C 5171
	    || ((*(event as *const XGenericEvent)).evtype == XI_Motion))    // C 5172
	|| (((*(event as *const XButtonEvent)).r#type == ButtonRelease      // C 5173
	     && (*(event as *const XButtonEvent)).button < 4)            // C 5174
	    || (*(event as *const XButtonEvent)).r#type == MotionNotify));   // C 5175
  #[cfg (all (not (feature = "have_xinput2"), not (feature = "have_pgtk")))]
  let move_p: bool = ! f.is_null ()                                     // C 5177
    && (((*(event as *const XButtonEvent)).r#type == ButtonRelease      // C 5179
	 && (*(event as *const XButtonEvent)).button < 4)
	|| (*(event as *const XButtonEvent)).r#type == MotionNotify);   // C 5180
  #[cfg (all (not (feature = "have_xinput2"), feature = "have_pgtk"))]
  let move_p: bool = ! f.is_null ()                                     // C 5177
    && (((*event).r#type == GDK_BUTTON_RELEASE                          // C 5182
	 && (*event).button.button < 4)
	|| (*event).r#type == GDK_MOTION_NOTIFY);                       // C 5183

  if press_p
    {
      /* Check if press occurred outside the edit widget.  */
      /* C 5145's `#ifndef HAVE_PGTK`; its `#else` is C 5147.  */
      #[cfg (not (feature = "have_pgtk"))]
      let gdpy: *mut GdkDisplay = gdk_x11_lookup_xdisplay (FRAME_X_DISPLAY! (f));   // C 5146
      #[cfg (feature = "have_pgtk")]
      let gdpy: *mut GdkDisplay = FRAME_X_DISPLAY! (f);                 // C 5148
      let gwin: *mut GdkWindow;                                         // C 5150
      /* C 5151's `#ifdef HAVE_GTK3`; its `#else` is C 5160.  */
      #[cfg (feature = "have_gtk3")]
      {
	/* C 5152's `#if GTK_CHECK_VERSION (3, 20, 0)`; its `#else` is C 5155.  */
	#[cfg (feature = "gtk_check_version_ge_3_20")]
	let gdev: *mut GdkDevice
	  = gdk_seat_get_pointer (gdk_display_get_default_seat (gdpy));      // C 5153-5154
	#[cfg (not (feature = "gtk_check_version_ge_3_20"))]
	let gdev: *mut GdkDevice = gdk_device_manager_get_client_pointer (   // C 5156
				     gdk_display_get_device_manager (gdpy));  // C 5157
	gwin = gdk_device_get_window_at_position (gdev, std::ptr::null_mut (),   // C 5159
						  std::ptr::null_mut ());
      }
      #[cfg (not (feature = "have_gtk3"))]
      { gwin = gdk_display_get_window_at_pointer (gdpy, std::ptr::null_mut (),   // C 5161
						  std::ptr::null_mut ()); }

      retval = gwin != gtk_widget_get_window ((*(FRAME_X_OUTPUT! (f) as *mut xp_output))   // C 5163
					      .edit_widget);
    }
  else if move_p
    {
      /* If we are releasing or moving the scroll bar, it has the grab.  */
      let w: *mut GtkWidget = gtk_grab_get_current ();                  // C 5189
      retval = ! w.is_null () && GTK_IS_SCROLLBAR! (w);                 // C 5190
    }

  return retval;                                                        // C 5193
}

/* C 5196's form feed and C 5197-5199's "Printing" banner, carried as C's own text; the whole
   section stands under C 5200's `#ifdef USE_CAIRO` (its `#endif` is C 5296), i.e. the port's
   `use_cairo` feature.  */
/* C: /***********************************************************************
   C: 			       Printing
   C:  ***********************************************************************/  */

/// C 5201: `static GtkPrintSettings *print_settings = NULL;` - C's file-scope settings the two
/// dialogs keep (C 5209-5210, 5278, 5288-5291) and `extract-abi.py`'s long-standing
/// `missing file-scope object` row retires here.  C `static`, so unexported (PORTING.md 0.2) and
/// behind the section's own gate.
#[cfg (all (feature = "use_gtk", feature = "use_cairo"))]
static mut print_settings: *mut GtkPrintSettings = std::ptr::null_mut ();
/// C 5202: `static GtkPageSetup *page_setup = NULL;` - the same for the page setup (C 5213-5215,
/// 5223-5224, 5280-5281) and the second of the two rows.
#[cfg (all (feature = "use_gtk", feature = "use_cairo"))]
static mut page_setup: *mut GtkPageSetup = std::ptr::null_mut ();

/* C 5244's `#define GETSETUP(f) make_float (f (page_setup, GTK_UNIT_POINTS))` and C 5253's
   `#undef`: the six uses inside `xg_get_page_setup`'s `return` are why the port carries it as a
   unit macro (the `input_event_bits!` shape), placed at C's own position - above the function that
   uses it.  */
#[cfg (all (feature = "use_gtk", feature = "use_cairo"))]
macro_rules! GETSETUP {
  ($f:expr) => { make_float ($f (page_setup, GTK_UNIT_POINTS)) };
}

/// C 5204-5216: `void xg_page_setup_dialog (void)` - the page-setup dialog: make the settings once
/// (C 5209-5210), run the dialog over the current setup (C 5211-5212), drop the old setup's
/// reference (C 5213-5214) and keep the new one (C 5215).  Non-`static` (`gtkutil.h` 166 declares
/// it and `xterm.c`'s print code calls it), so `#[unsafe(no_mangle)]` with the C ABI.  C 5282's
/// `list_length` returns `ptrdiff_t` where `gtk_print_operation_set_n_pages` takes a `gint`, and
/// C 5290-5291's `g_object_ref`/`_get_print_settings` return `gpointer`/`GtkPrintSettings *`, so the
/// two conversions C performs implicitly are explicit casts here (`as gint`, `as gpointer`).
#[cfg (all (feature = "use_gtk", feature = "use_cairo"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_page_setup_dialog ()   // C 5205-5216
{
  let mut new_page_setup: *mut GtkPageSetup = std::ptr::null_mut ();    // C 5207 (`= NULL`)

  if print_settings.is_null ()                                          // C 5209
    { print_settings = gtk_print_settings_new (); }                     // C 5210
  new_page_setup = gtk_print_run_page_setup_dialog (std::ptr::null_mut (),   // C 5211
						    page_setup, print_settings);   // C 5212
  if ! page_setup.is_null ()                                            // C 5213
    { g_object_unref (page_setup as gpointer); }                        // C 5214
  page_setup = new_page_setup;                                          // C 5215
}

/// C 5218-5254: `Lisp_Object xg_get_page_setup (void)` - the page setup as the alist the Lisp
/// printer code reads: orientation as one of four symbols (C 5226-5242's `switch`, the port's
/// `match` with C's five labels in C's order) and the six measurements as floats (C 5245-5252,
/// through the `GETSETUP` macro above).  Non-`static` (`gtkutil.h` 165 declares it).
///
/// C 5240-5241's `default: eassume (false);` is the port's wildcard arm: `eassume! (false)` is what
/// that macro does in a release build too (the file's own reading, C 4411's `emacs_abort` shape).
/// C 5246's `list (...)` is the mirror's **macro** of that name (`include/lisp.rs` 3281, C's
/// variadic `list`), so the call is `list! (…)` - the one place in this section where C's name is
/// spelled with a `!`.
#[cfg (all (feature = "use_gtk", feature = "use_cairo"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_get_page_setup () -> Lisp_Object   // C 5219-5254
{
  /* C 5221's `Lisp_Object orientation_symbol;` is written by four of C's five labels and the fifth
     aborts; Rust's borrow checker cannot see that, so the port zeroes it the way this file's other
     `Lisp_Object` locals start (`lisp_h_Qnil ()`, PORTING.md 1.5) - the value the wildcard arm
     leaves behind is never read, because `eassume! (false)` does not return.  */
  let mut orientation_symbol: Lisp_Object = lisp_h_Qnil ();             // C 5221

  if page_setup.is_null ()                                              // C 5223
    { page_setup = gtk_page_setup_new (); }                             // C 5224

  /* C 5226's `switch (gtk_page_setup_get_orientation (page_setup))` and its five labels
     (PORTING.md 2.2: the port's `match`, the labels as constant patterns).  */
  match gtk_page_setup_get_orientation (page_setup)                     // C 5226
    {
      GTK_PAGE_ORIENTATION_PORTRAIT =>                                  // C 5228
	{ orientation_symbol = Qportrait (); }                          // C 5229

      GTK_PAGE_ORIENTATION_LANDSCAPE =>                                 // C 5231
	{ orientation_symbol = Qlandscape (); }                          // C 5232

      GTK_PAGE_ORIENTATION_REVERSE_PORTRAIT =>                          // C 5234
	{ orientation_symbol = Qreverse_portrait (); }                  // C 5235

      GTK_PAGE_ORIENTATION_REVERSE_LANDSCAPE =>                         // C 5237
	{ orientation_symbol = Qreverse_landscape (); }                  // C 5238

      _ =>                                                             // C 5240
	{ eassume! (false); }                                            // C 5241
    }

  return
    list! (Fcons (Qorientation (), orientation_symbol),                 // C 5246
	  Fcons (Qwidth (), GETSETUP! (gtk_page_setup_get_page_width)),   // C 5247
	  Fcons (Qheight (), GETSETUP! (gtk_page_setup_get_page_height)),   // C 5248
	  Fcons (Qleft_margin (), GETSETUP! (gtk_page_setup_get_left_margin)),   // C 5249
	  Fcons (Qright_margin (), GETSETUP! (gtk_page_setup_get_right_margin)),   // C 5250
	  Fcons (Qtop_margin (), GETSETUP! (gtk_page_setup_get_top_margin)),   // C 5251
	  Fcons (Qbottom_margin (), GETSETUP! (gtk_page_setup_get_bottom_margin)));   // C 5252
}

/// C 5256-5269: `static void draw_page (GtkPrintOperation *operation, GtkPrintContext *context,
/// gint page_nr, gpointer user_data)` - the `draw-page` handler: the `user_data` is C 5283's
/// address of the frames list, the page number indexes it, and the frame is drawn through the
/// face's own cairo entry point (C 5264-5268's `#ifndef HAVE_PGTK` pair).  C `static`, so a plain
/// `unsafe extern "C" fn` (a GObject signal handler needs the C ABI, the `find_scrollbar_cb` shape);
/// C's unused `operation` parameter stays unused, and C 5261's `make_fixnum (page_nr)` carries the
/// `gint`-to-`EMACS_INT` conversion C performs implicitly (`make_fixnum` takes `EMACS_INT`).
#[cfg (all (feature = "use_gtk", feature = "use_cairo"))]
unsafe extern "C" fn draw_page (operation: *mut GtkPrintOperation,
				context: *mut GtkPrintContext, page_nr: gint,
				user_data: gpointer)   // C 5257-5269
{
  let frames: Lisp_Object = *((user_data as *mut Lisp_Object));         // C 5260
  let f: *mut frame = XFRAME (Fnth (make_fixnum (page_nr as EMACS_INT), frames));   // C 5261
  let cr: *mut cairo_t = gtk_print_context_get_cairo_context (context);   // C 5262

  /* C 5264's `#ifndef HAVE_PGTK`; its `#else` is C 5266.  */
  #[cfg (not (feature = "have_pgtk"))]
  { x_cr_draw_frame (cr, f); }                                          // C 5265
  #[cfg (feature = "have_pgtk")]
  { pgtk_cr_draw_frame (cr, f); }                                       // C 5267
}

/// C 5271-5294: `void xg_print_frames_dialog (Lisp_Object frames)` - the print dialog: build the
/// (`frames` is `mut` in the port only because C 5283 hands its address to the signal handler, the
/// `mut`-parameter shape slice 20 uses)
/// operation (C 5277), hand it the remembered settings and setup (C 5278-5281), set the page count
/// from the list (C 5282), connect `draw_page` with the list's address as its data (C 5283), run
/// the dialog (C 5284-5285) and - when the user applied - re-take the settings the run produced
/// (C 5286-5292) before dropping the operation (C 5293).  Non-`static` (`gtkutil.h` 164 declares
/// it).
#[cfg (all (feature = "use_gtk", feature = "use_cairo"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_print_frames_dialog (mut frames: Lisp_Object)   // C 5272-5294
{
  let print: *mut GtkPrintOperation;                                    // C 5274
  let res: GtkPrintOperationResult;                                     // C 5275

  print = gtk_print_operation_new ();                                   // C 5277
  if ! print_settings.is_null ()                                        // C 5278
    { gtk_print_operation_set_print_settings (print, print_settings); }   // C 5279
  if ! page_setup.is_null ()                                            // C 5280
    { gtk_print_operation_set_default_page_setup (print, page_setup); }   // C 5281
  gtk_print_operation_set_n_pages (print, list_length (frames) as gint);   // C 5282
  g_signal_connect! (print, c"draw-page".as_ptr (), draw_page,          // C 5283
		     ((&raw mut frames) as gpointer));
  res = gtk_print_operation_run (print, GTK_PRINT_OPERATION_ACTION_PRINT_DIALOG,   // C 5284
				 std::ptr::null_mut (), std::ptr::null_mut ());   // C 5285
  if res == GTK_PRINT_OPERATION_RESULT_APPLY                            // C 5286
    {
      if ! print_settings.is_null ()                                    // C 5288
	{ g_object_unref (print_settings as gpointer); }                 // C 5289
      print_settings
	= g_object_ref (gtk_print_operation_get_print_settings (print) as gpointer)
	  as *mut GtkPrintSettings;                                      // C 5290-5291
    }
  g_object_unref (print as gpointer);                                   // C 5293
}

/* C 5296's `#endif` closes C 5200's `#ifdef USE_CAIRO`.  */
/* `x_cr_draw_frame` (xterm.h 1817: `extern void x_cr_draw_frame (cairo_t *, struct frame *);`,
   defined by `xterm.c` and carried by `src/xterm.rs` 6950) is a same-program declaration no mirror
   in this unit's graph carries - `include/xterm.rs` has no row for it - so it stands at the use
   site under the gate its definition carries (`src/xterm.rs` 6949's
   `all (have_x_windows, use_cairo)`), Owed 18's class.  The pgtk face's arm comes from
   `include/pgtkterm.rs` 722 as it should.  */
#[cfg (all (feature = "use_gtk", feature = "use_cairo", not (feature = "have_pgtk")))]
unsafe extern "C" {
  pub fn x_cr_draw_frame (cr: *mut cairo_t, f: *mut frame);             // xterm.h 1817
}

/* C 5299's form feed and C 5300-5302's "Tool bar functions" banner, carried as C's own text.  */
/* C: /***********************************************************************
   C:                       Tool bar functions
   C:  ***********************************************************************/  */

/* C 5303-5320: the four `GObject` data keys the tool bar code stores and reads - each a string
   macro of *this file* in C, so PORTING.md 2.1's string-macro rule applies and the port writes it
   as a `&CStr` constant (the `src/widget.rs` 120-135 `XtN*` shape), taking `.as_ptr ()` at each
   call site: the difference from `XG_FRAME_DATA` above is that this one is defined in `gtkutil.h`
   and never compared, while these four are C's own `#define`s that `extract-abi.py` compares as
   *bytes*, and a `&CStr` constant is the spelling that check reads.  These are also the four
   `XG_TOOL_BAR_*` rows the tool has carried since the first slice.  */

/// C 5303-5305's comment, C's own text.
/* C: /* The key for the data we put in the GtkImage widgets.  The data is
   C:    the image used by Emacs.  We use this to see if we need to update
   C:    the GtkImage with a new image.  */  */
#[cfg (feature = "use_gtk")]
pub const XG_TOOL_BAR_IMAGE_DATA: &core::ffi::CStr = c"emacs-tool-bar-image";   // C 5306

/* C 5308-5309's comment, C's own text.  */
/* C: /* The key for storing the latest modifiers so the activate callback can
   C:    get them.  */  */
#[cfg (feature = "use_gtk")]
pub const XG_TOOL_BAR_LAST_MODIFIER: &core::ffi::CStr = c"emacs-tool-bar-modifier";   // C 5310

/// C 5312-5314's comment, C's own text.
/* C: /* The key for the data we put in the GtkImage widgets.  The data is
   C:    the stock name used by Emacs.  We use this to see if we need to update
   C:    the GtkImage with a new image.  */  */
#[cfg (feature = "use_gtk")]
pub const XG_TOOL_BAR_STOCK_NAME: &core::ffi::CStr = c"emacs-tool-bar-stock-name";   // C 5315

/// C 5317-5318's comment, C's own text (`As above, but this is used for named theme widgets, as
/// opposed to stock items.`).
/* C: /* As above, but this is used for named theme widgets, as opposed to
   C:    stock items.  */  */
#[cfg (feature = "use_gtk")]
pub const XG_TOOL_BAR_ICON_NAME: &core::ffi::CStr = c"emacs-tool-bar-icon-name";   // C 5319

/* C 5321-5325's comment above the button callback, carried as C's own text, then C 5326-5336.  */

/// C 5326-5336: `static gboolean xg_tool_bar_button_cb (GtkWidget *widget, GdkEventButton *event,
/// gpointer user_data)` - the `button-press-event` handler that remembers the modifying state GDK
/// reports (C 5333 stores it under `XG_TOOL_BAR_LAST_MODIFIER` for the activate callback below).
/// C `static`, but a GObject signal handler needs the C ABI, so `unsafe extern "C" fn` (the
/// `find_scrollbar_cb` shape); C 5335's `FALSE` is the mirror's `gboolean` constant, and its
/// `(gpointer) state` is the port's `as gpointer` (`intptr_t` is pointer-sized, so C's conversion
/// is exact).
/* C: /* Callback function invoked when a tool bar item is pressed.
   C:    W is the button widget in the tool bar that got pressed,
   C:    CLIENT_DATA is an integer that is the index of the button in the
   C:    tool bar.  0 is the first button.  */  */
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn xg_tool_bar_button_cb (widget: *mut GtkWidget,
					    event: *mut GdkEventButton,
					    user_data: gpointer) -> gboolean   // C 5327-5336
{
  let state: intptr_t = (*event).state as intptr_t;                     // C 5331
  let ptr: gpointer = state as gpointer;                                // C 5332
  g_object_set_data (G_OBJECT! (widget), XG_TOOL_BAR_LAST_MODIFIER.as_ptr (), ptr);   // C 5333
  return FALSE;                                                         // C 5335
}

/* C 5338-5342's comment above the activate callback, carried as C's own text, then C 5343-5380.  */

/// C 5343-5380: `static void xg_tool_bar_callback (GtkWidget *w, gpointer client_data)` - the
/// `clicked`/`activate` handler: recover the button's index from `client_data` (C 5346) and the
/// modifiers C 5333 stored (C 5347-5348), find the frame the tool bar belongs to (C 5350), and turn
/// the click into a `TOOL_BAR_EVENT` for that item's key (C 5355-5374), converting GDK's modifier
/// bits to the reference's through the face's own converter (C 5369-5373) and giving the frame back its
/// focus (C 5378).  C `static`, C ABI as above.
///
/// C 5351's `struct frame *f` is assigned from `g_object_get_data`'s `gpointer`, so the port
/// spells C's conversion (`as *mut frame`); C 5353's `EVENT_INIT (event)` takes the *struct* in
/// C's macro and the mirror's function takes its address (`include/termhooks.rs` 131-135), so the
/// port writes `EVENT_INIT (&raw mut event)`; C 5348's `mod` is a Rust keyword, so the local is
/// `mod_` (the `src/pgtkterm.rs` 7589 reading of the same name); C 5360's `AREF` and C 5361's
/// `XSETFRAME` keep their macro forms; the two enum constants are `c_int` where `idx` is an
/// `intptr_t`, so C 5358/5360's implicit widening is the port's `as intptr_t`; and the two
/// modifier converters return `int` where `input_event.modifiers` is a `c_uint`
/// (`include/termhooks.rs` 118), so C 5370/5372's implicit conversion is the port's `as c_uint`.
/* C: /* Callback function invoked when a tool bar item is pressed.
   C:    W is the button widget in the tool bar that got pressed,
   C:    CLIENT_DATA is an integer that is the index of the button in the
   C:    tool bar.  0 is the first button.  */  */
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn xg_tool_bar_callback (w: *mut GtkWidget, client_data: gpointer)   // C 5344-5380
{
  /* C 5358/5360's `TOOL_BAR_ITEM_NSLOTS`/`TOOL_BAR_ITEM_KEY` are `enum tool_bar_item_idx`'s
     (`dispextern.h` 3440-3495) and live in `include/dispextern.rs` 2800's
     `dispextern_unit_names` module, whose items are not in scope unqualified - so the two names
     come in here (the `x11_constants` shape slice 24 used).  */
  use dispextern_unit_names::{TOOL_BAR_ITEM_KEY, TOOL_BAR_ITEM_NSLOTS};

  let mut idx: intptr_t = client_data as intptr_t;                      // C 5346
  let gmod: gpointer
    = g_object_get_data (G_OBJECT! (w), XG_TOOL_BAR_LAST_MODIFIER.as_ptr ());   // C 5347
  let mod_: intptr_t = gmod as intptr_t;                                // C 5348 (`mod`)

  let f: *mut frame = g_object_get_data (G_OBJECT! (w), XG_FRAME_DATA) as *mut frame;   // C 5350
  let mut key: Lisp_Object;                                             // C 5351
  let mut frame: Lisp_Object;
  /* C 5352's `struct input_event event;` is uninitialised until C 5353's `EVENT_INIT` writes the
     whole record; the port's `EVENT_INIT` takes its address, and `&raw mut` on an uninitialised
     local is `E0381` (measured), so the local starts zeroed the way slice 16 fixed
     `style_changed_cb`'s (PORTING.md 1.5).  */
  let mut event: input_event = std::mem::zeroed ();                     // C 5352
  EVENT_INIT (&raw mut event);                                          // C 5353

  if f.is_null () || (*f).n_tool_bar_items == 0 || NILP ((*f).tool_bar_items)   // C 5355
    { return; }

  idx *= TOOL_BAR_ITEM_NSLOTS as intptr_t;                              // C 5358

  key = AREF ((*f).tool_bar_items, idx + TOOL_BAR_ITEM_KEY as intptr_t);   // C 5360
  XSETFRAME! (frame, f);                                                // C 5361

  /* C 5363's `event.kind = TOOL_BAR_EVENT;` is the port's kind accessor: `struct input_event`'s
     `kind` is the low half of its `bits` word (`include/termhooks.rs` 114-129), which every unit
     reaches through its own `input_event_bits!` copy (PORTING.md P-80) - the same spelling
     C 3134/2052 in this file already use.  */
  input_event_bits! (kind, (&raw mut event), TOOL_BAR_EVENT);           // C 5363
  event.frame_or_window = frame;                                        // C 5364
  event.arg = key;                                                      // C 5365
  /* Convert between the modifier bits GDK uses and the modifier bits
     Emacs uses.  This assumes GDK and X masks are the same, which they are when
     this is written.  */
  /* C 5369's `#ifndef HAVE_PGTK`; its `#else` is C 5371.  */
  #[cfg (not (feature = "have_pgtk"))]
  { event.modifiers
      = x_x_to_emacs_modifiers (FRAME_DISPLAY_INFO! (f), mod_ as c_int) as c_uint; }   // C 5370
  #[cfg (feature = "have_pgtk")]
  { event.modifiers
      = pgtk_gtk_to_emacs_modifiers (FRAME_DISPLAY_INFO! (f), mod_ as c_int) as c_uint; }   // C 5372
  kbd_buffer_store_event (&raw mut event as *mut c_void);               // C 5374

  /* Return focus to the frame after we have clicked on a detached
     tool bar button. */
  (*FRAME_TERMINAL! (f)).focus_frame_hook.unwrap () (f as *mut c_void, false);   // C 5378
}

/* `x_x_to_emacs_modifiers` (xterm.h 1826: `extern int x_x_to_emacs_modifiers (struct
   x_display_info *, int);`, defined by `xterm.c` and carried by `src/xterm.rs` 24827) is a
   same-program declaration no mirror in this unit's graph carries, so C 5370's call needs its
   prototype here - the `x_scroll_bar_configure` class (Owed 18), under its definition's gate.  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" {
  pub fn x_x_to_emacs_modifiers (dpyinfo: *mut x_display_info, state: c_int) -> c_int;   // xterm.h 1826
}

/* C 5393's blank and the four functions of the tool bar body that follow the two entry callbacks:
   `xg_get_tool_bar_widgets`, `xg_tool_bar_help_callback` and the GTK2-only
   `xg_tool_bar_item_expose_callback`.  */

/// C 5381-5391: `static GtkWidget *xg_get_tool_bar_widgets (GtkWidget *vb, GtkWidget **wimage)` -
/// the two children of a tool bar item's box, classified by `GTK_IS_IMAGE`/`GTK_IS_LABEL`: the
/// image goes out through `*wimage` and the label (or the other child) is the return value.  C
/// `static`, but its first parameter is written by the caller, so the C ABI is not needed - a plain
/// `unsafe fn`.  C 5386's ternary is the port's `if`/`else` (the file's `part = if … else` shape),
/// and C 5385/5386's `clist->data`/`clist->next->data` are `gpointer`s that C converts implicitly,
/// so the port spells `as *mut GtkWidget`.
#[cfg (feature = "use_gtk")]
unsafe fn xg_get_tool_bar_widgets (vb: *mut GtkWidget, wimage: *mut *mut GtkWidget)
  -> *mut GtkWidget   // C 5382-5391
{
  let clist: *mut GList = gtk_container_get_children (GTK_CONTAINER! (vb));   // C 5384
  let c1: *mut GtkWidget = (*clist).data as *mut GtkWidget;             // C 5385
  let c2: *mut GtkWidget
    = if ! (*clist).next.is_null () { (*(*clist).next).data as *mut GtkWidget }   // C 5386
      else { std::ptr::null_mut () };

  *wimage = if GTK_IS_IMAGE! (c1) { c1 } else { c2 };                    // C 5388
  g_list_free (clist);                                                  // C 5389
  return if GTK_IS_LABEL! (c1) { c1 } else { c2 };                      // C 5390
}

/* C 5394-5401's comment above the help callback, carried as C's own text, then C 5403-5430.  */

/// C 5403-5430: `static gboolean xg_tool_bar_help_callback (GtkWidget *w, GdkEventCrossing *event,
/// gpointer client_data)` - the `enter-notify-event`/`leave-notify-event` handler: on entering the
/// item it indexes `TOOL_BAR_ITEM_HELP` (falling back to `TOOL_BAR_ITEM_CAPTION` when the help is
/// nil) and on leaving it clears the help, then hands both to `kbd_buffer_store_help_event`.  C
/// `static`, C ABI as a signal handler (the `find_scrollbar_cb` shape); C 5412/5420's `NILP` and
/// C 5426's `XSETFRAME` keep their macro forms, and the two `TOOL_BAR_ITEM_*` names come in from
/// `include/dispextern.rs`'s `dispextern_unit_names` module as in the slice above (with C's
/// `c_int`-to-`intptr_t` widening spelled `as intptr_t`).
/* C: /* This callback is called when the mouse enters or leaves a tool bar item.
   C:    It is used for displaying and hiding the help text.
   C:    W is the tool bar item, a button.
   C:    EVENT is either an enter event or leave event.
   C:    CLIENT_DATA is an integer that is the index of the button in the
   C:    tool bar.  0 is the first button.
   C:
   C:    Returns FALSE to tell GTK to keep processing this event.  */  */
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn xg_tool_bar_help_callback (w: *mut GtkWidget,
						event: *mut GdkEventCrossing,
						client_data: gpointer) -> gboolean   // C 5404-5430
{
  use dispextern_unit_names::{TOOL_BAR_ITEM_CAPTION, TOOL_BAR_ITEM_HELP, TOOL_BAR_ITEM_NSLOTS};

  let mut idx: intptr_t = client_data as intptr_t;                      // C 5408
  let f: *mut frame = g_object_get_data (G_OBJECT! (w), XG_FRAME_DATA) as *mut frame;   // C 5409
  let mut help: Lisp_Object;                                            // C 5410
  let mut frame: Lisp_Object;

  if f.is_null () || (*f).n_tool_bar_items == 0 || NILP ((*f).tool_bar_items)   // C 5412
    { return FALSE; }

  if (*event).r#type == GDK_ENTER_NOTIFY                                 // C 5415
    {
      idx *= TOOL_BAR_ITEM_NSLOTS as intptr_t;                           // C 5417
      help = AREF ((*f).tool_bar_items, idx + TOOL_BAR_ITEM_HELP as intptr_t);   // C 5418

      if NILP (help)                                                     // C 5420
	{ help = AREF ((*f).tool_bar_items, idx + TOOL_BAR_ITEM_CAPTION as intptr_t); }   // C 5421
    }
  else
    { help = Qnil (); }                                                  // C 5424

  XSETFRAME! (frame, f);                                                 // C 5426
  kbd_buffer_store_help_event (frame, help);                             // C 5427

  return FALSE;                                                          // C 5429
}

/* C 5433-5441's comment above the GTK2-only expose callback, carried as C's own text, then
   C 5443's `#ifndef HAVE_GTK3` and C 5445-5462.  */

/// C 5445-5462: `static gboolean xg_tool_bar_item_expose_callback (GtkWidget *w, GdkEventExpose
/// *event, gpointer client_data)` - GTK2's workaround for `GtkImage` drawing a partial redraw in
/// the wrong place: it grows the event's `area` to the drawable's whole size.  C `static`, C ABI as
/// a signal handler; the whole function stands under C 5443's `#ifndef HAVE_GTK3`.  C 5451's
/// `event->window` is a `GdkWindow` where `gdk_drawable_get_size` takes GTK2's abstract
/// `GdkDrawable`, so the port spells that conversion with a cast (P-72 rule 3), C 5452/5453's
/// two ternaries are the port's `if`/`else`, and C 5449's two locals start zeroed (see below).
/* C: /* This callback is called when a tool bar item shall be redrawn.
   C:    It modifies the expose event so that the GtkImage widget redraws the
   C:    whole image.  This to overcome a bug that makes GtkImage draw the image
   C:    in the wrong place when it tries to redraw just a part of the image.
   C:    W is the GtkImage to be redrawn.
   C:    EVENT is the expose event for W.
   C:    CLIENT_DATA is unused.
   C:
   C:    Returns FALSE to tell GTK to keep processing this event.  */  */
#[cfg (all (feature = "use_gtk", not (feature = "have_gtk3")))]
unsafe extern "C" fn xg_tool_bar_item_expose_callback (w: *mut GtkWidget,
						       event: *mut GdkEventExpose,
						       client_data: gpointer) -> gboolean   // C 5445-5462
{
  /* C 5449's `gint width, height;` are written by C 5451's call and read at C 5452; borrowck cannot
     see the write through the raw-pointer arguments, so the port zeroes them (PORTING.md 1.5 - the
     same finding as slice 20's `msl`).  */
  let mut width: gint = 0;                                              // C 5449
  let mut height: gint = 0;

  gdk_drawable_get_size ((*event).window as *mut GdkDrawable,           // C 5451
			 (&raw mut width), (&raw mut height));
  (*event).area.x
    -= if width > (*event).area.width { width - (*event).area.width } else { 0 };   // C 5452
  (*event).area.y
    -= if height > (*event).area.height { height - (*event).area.height } else { 0 };   // C 5453

  (*event).area.x = max (0, (*event).area.x);                           // C 5455
  (*event).area.y = max (0, (*event).area.y);                           // C 5456

  (*event).area.width = max (width, (*event).area.width);               // C 5458
  (*event).area.height = max (height, (*event).area.height);            // C 5459

  return FALSE;                                                         // C 5461
}

/* `kbd_buffer_store_help_event` (keyboard.h 486 declares it; `keyboard.c` defines it and
   `src/keyboard.rs` 4317 carries it) is declared by `src/w32menu.rs` 870 and `src/xmenu.rs` 914
   each for its own unit, and no mirror in this unit's graph has a row, so C 5427's call needs its
   copy here - Owed 18's class, the `x_scroll_bar_configure` shape.  */
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  pub fn kbd_buffer_store_help_event (frame: Lisp_Object, help: Lisp_Object);   // keyboard.h 486
}

/* C 5465-5466's comment and the tool bar's packing and creation: `xg_pack_tool_bar`, C 5505's
   forward declaration of `xg_update_tool_bar_sizes`, `tb_size_cb` and `xg_create_tool_bar`.  */

/// C 5467-5503: `static void xg_pack_tool_bar (struct frame *f, Lisp_Object pos)` - pack the
/// frame's tool bar into the hbox (`left`/`right`) or the vbox (`top`/`bottom`), oriented
/// vertically in the first case and horizontally in the second, and reorder it to the front when
/// C 5484/5496 ask; C 5488/5500/5502 then record where it went.  C `static` and no caller takes its
/// address, so a plain `unsafe fn`.  C 5470's `f->output_data.xp` is the file's `#[cfg]` pair
/// (C 35/38's `#define xp`), C 5476-5477's ternary is the port's `if`/`else` (the C 5386 shape),
/// C 5492's `!= 0` is the port's null check, C 5499's `bool` position is `as gint` (the mirror's
/// `gtk_box_reorder_child` takes `gint`), and C 5488/5500/5502's three `bool_bf` writes are the arm
/// pair Owed 11's row records: `xterm.h`'s `x_output` keeps those two bits in its storage unit,
/// while the pgtk arm writes through `include/pgtkterm.rs` 379-387's accessors.
/* C: /* Attach a tool bar to frame F.  */  */
#[cfg (feature = "use_gtk")]
unsafe fn xg_pack_tool_bar (f: *mut frame, pos: Lisp_Object)   // C 5467-5503
{
  /* C 5470's `f->output_data.xp`: the `#[cfg]` pair is C 35/38's `#define xp`.  */
  #[cfg (not (feature = "have_pgtk"))]
  let x: *mut xp_output = (*f).output_data.x as *mut xp_output;         // C 5470 (`xp` = `x`)
  #[cfg (feature = "have_pgtk")]
  let x: *mut xp_output = (*f).output_data.pgtk as *mut xp_output;      // C 5470 (`xp` = `pgtk`)
  let into_hbox: bool = EQ (pos, Qleft ()) || EQ (pos, Qright ());      // C 5471
  let top_widget: *mut GtkWidget = (*x).toolbar_widget;                 // C 5472

  gtk_orientable_set_orientation (GTK_ORIENTABLE! ((*x).toolbar_widget),   // C 5474
				  if into_hbox { GTK_ORIENTATION_VERTICAL }
				  else { GTK_ORIENTATION_HORIZONTAL });

  if into_hbox                                                          // C 5479
    {
      gtk_box_pack_start (GTK_BOX! ((*x).hbox_widget), top_widget,      // C 5481
			  FALSE, FALSE, 0);

      if EQ (pos, Qleft ())                                             // C 5484
	{
	  gtk_box_reorder_child (GTK_BOX! ((*x).hbox_widget),           // C 5485-5487
				 top_widget, 0);
	}
      /* C 5488's `x->toolbar_in_hbox = true;` - the arm pair above (C's bit, not a field).  */
      #[cfg (not (feature = "have_pgtk"))]
      { (*x).toolbar_in_hbox = true; }
      #[cfg (feature = "have_pgtk")]
      { pgtk_output_bits! (toolbar_in_hbox, x, true); }
    }
  else
    {
      let vbox_pos: bool = ! (*x).menubar_widget.is_null ();            // C 5492
      gtk_box_pack_start (GTK_BOX! ((*x).vbox_widget), top_widget,      // C 5493
			  FALSE, FALSE, 0);

      if EQ (pos, Qtop ())                                              // C 5496
	{
	  gtk_box_reorder_child (GTK_BOX! ((*x).vbox_widget),           // C 5497-5499
				 top_widget, vbox_pos as gint);
	}
      #[cfg (not (feature = "have_pgtk"))]                              // C 5500
      { (*x).toolbar_in_hbox = false; }
      #[cfg (feature = "have_pgtk")]
      { pgtk_output_bits! (toolbar_in_hbox, x, false); }
    }
  #[cfg (not (feature = "have_pgtk"))]                                  // C 5502
  { (*x).toolbar_is_packed = true; }
  #[cfg (feature = "have_pgtk")]
  { pgtk_output_bits! (toolbar_is_packed, x, true); }
}

/* C 5505: `static bool xg_update_tool_bar_sizes (struct frame *f);` - a forward declaration whose
   definition the remainder carries (C 5762), so `tb_size_cb`'s C 5517 call is one of the sites
   P-91 ①/④ records: a `static` definition of the same file, its C line known, not yet ported.
   Rust has no prototype (PORTING.md 0.1-12 drops C's), so the call site carries the wait.  */

/// C 5507-5519: `static void tb_size_cb (GtkWidget *widget, GdkRectangle *allocation, gpointer
/// user_data)` - the tool bar's `size-allocate` handler: it asks `xg_update_tool_bar_sizes` whether
/// the bar's size changed and, when it did, asks for a frame resize with C 5518's six arguments.
/// C `static` and reached through `G_CALLBACK` (C 5554), so `unsafe extern "C" fn`; C 5515's
/// `gpointer` is `as *mut frame`.
/* C: /* When tool bar is created it has one preferred size.  But when size is
   C:    allocated between widgets, it may get another.  So we must update
   C:    size hints if tool bar size changes.  Seen on Fedora 18 at least.  */  */
#[cfg (feature = "use_gtk")]
unsafe extern "C" fn tb_size_cb (widget: *mut GtkWidget, allocation: *mut GdkRectangle,
				 user_data: gpointer)   // C 5507-5519
{
  let f: *mut frame = user_data as *mut frame;                          // C 5515

  if xg_update_tool_bar_sizes (f)                                       // C 5517
    { adjust_frame_size (f, -1, -1, 2, false, Qtool_bar_lines ()); }    // C 5518
}

/* C 5521's comment above `xg_create_tool_bar`, carried as C's own text.  */
/* C: /* Create a tool bar for frame F.  */  */

/// C 5523-5559: `static void xg_create_tool_bar (struct frame *f)` - make the frame's tool bar:
/// the `xg_frame_tb_info` record on the outer widget is created on first use (with C 5536-5540's
/// six fields), then the bar itself (`gtk_toolbar_new`), its GTK name, its style and orientation
/// and the `size-allocate` connection to `tb_size_cb`, and finally, under GTK3, the
/// `primary-toolbar` class on its style context.  C `static`, no address taken, so a plain
/// `unsafe fn`.  C 5526's `f->output_data.xp` is the `#[cfg]` pair, C 5530-5532's implicit
/// `gpointer` conversion is `as *mut xg_frame_tb_info`, C 5535's `xmalloc (sizeof (*tbinfo))` is
/// `size_of::<xg_frame_tb_info> ()` with the same cast, C 5538's chained assignment is two
/// statements (both zero - no aliasing, so the order does not matter), and C 5528's uninitialised
/// GTK3 local is a `let mut` whose only writer is C 5555-5558's own `#[cfg]` block.
#[cfg (feature = "use_gtk")]
unsafe fn xg_create_tool_bar (f: *mut frame)   // C 5523-5559
{
  /* C 5526's `f->output_data.xp`: the `#[cfg]` pair is C 35/38's `#define xp`.  */
  #[cfg (not (feature = "have_pgtk"))]
  let x: *mut xp_output = (*f).output_data.x as *mut xp_output;         // C 5526
  #[cfg (feature = "have_pgtk")]
  let x: *mut xp_output = (*f).output_data.pgtk as *mut xp_output;      // C 5526
  /* C 5527-5529's `#ifdef HAVE_GTK3`: `GtkStyleContext *gsty;` - C 5555-5558 is its only writer.  */
  #[cfg (feature = "have_gtk3")]
  let mut gsty: *mut GtkStyleContext;                                   // C 5528
  let mut tbinfo: *mut xg_frame_tb_info
    = g_object_get_data (G_OBJECT! (FRAME_GTK_OUTER_WIDGET! (f)),       // C 5530-5532
			 TB_INFO_KEY.as_ptr ()) as *mut xg_frame_tb_info;

  if tbinfo.is_null ()                                                  // C 5533
    {
      tbinfo = xmalloc (core::mem::size_of::<xg_frame_tb_info> ())      // C 5535
	as *mut xg_frame_tb_info;
      (*tbinfo).last_tool_bar = Qnil ();                                // C 5536
      (*tbinfo).style = Qnil ();                                        // C 5537
      (*tbinfo).hmargin = 0;                                            // C 5538
      (*tbinfo).vmargin = 0;
      (*tbinfo).dir = GTK_TEXT_DIR_NONE;                                // C 5539
      (*tbinfo).n_last_items = 0;                                       // C 5540
      g_object_set_data (G_OBJECT! (FRAME_GTK_OUTER_WIDGET! (f)),       // C 5541-5543
			 TB_INFO_KEY.as_ptr (), tbinfo as gpointer);
    }

  (*x).toolbar_widget = gtk_toolbar_new ();                             // C 5546

  gtk_widget_set_name ((*x).toolbar_widget, c"emacs-toolbar".as_ptr ());   // C 5548

  gtk_toolbar_set_style (GTK_TOOLBAR! ((*x).toolbar_widget), GTK_TOOLBAR_ICONS);   // C 5550
  gtk_orientable_set_orientation (GTK_ORIENTABLE! ((*x).toolbar_widget),   // C 5551-5552
				  GTK_ORIENTATION_HORIZONTAL);
  g_signal_connect! ((*x).toolbar_widget, c"size-allocate".as_ptr (),   // C 5553-5554
		     tb_size_cb, f as gpointer);
  /* C 5555-5558's `#ifdef HAVE_GTK3`.  */
  #[cfg (feature = "have_gtk3")]
  {
    gsty = gtk_widget_get_style_context ((*x).toolbar_widget);          // C 5556
    gtk_style_context_add_class (gsty, c"primary-toolbar".as_ptr ());   // C 5557
  }
}

/* C 5560-5561's blanks and C 5562's `#define PROP`, then C 5564-5565's comment and the tool bar's
   item creation: `find_rtl_image` and `xg_make_tool_item`.  */

/// C 5562: `#define PROP(IDX) AREF (f->tool_bar_items, i * TOOL_BAR_ITEM_NSLOTS + (IDX))` - a
/// token macro whose body reads the *enclosing* function's `f` and `i` (C macros are unhygienic;
/// this is the `xg_frame_tb_info`/`PROP` family's shape).  Rust's `macro_rules!` is hygienic, so the
/// port passes both in - `PROP! (f, i, TOOL_BAR_ITEM_IMAGES)` - and keeps C's arithmetic (three
/// `c_int`s, converted to `AREF`'s `isize` at the end).  `TOOL_BAR_ITEM_*` live in the
/// `dispextern_unit_names` module, which the macro names by path (`use` in a macro body would have
/// to resolve at the definition site anyway).
#[cfg (feature = "use_gtk")]
macro_rules! PROP {
  ($f:expr, $i:expr, $idx:expr) => {
    AREF ((*$f).tool_bar_items,
          (($i) * dispextern_unit_names::TOOL_BAR_ITEM_NSLOTS + ($idx)) as isize)
  };
}

/// C 5567-5591: `static Lisp_Object find_rtl_image (struct frame *f, Lisp_Object image,
/// Lisp_Object rtl)` - look for the right-to-left twin of an image: `rtl`'s non-directory part is
/// taken once, then every tool bar item's own image is reduced the same way (through
/// `file_name_sans_extension`) and the first match is returned; `image` comes back untouched when no
/// item matches.  C `static`, no address taken, so a plain `unsafe fn`; `image` is a parameter C
/// writes, so it is `mut`.  C 5578's assignment inside the condition is the port's two statements
/// (the `xg_get_file_with_chooser` shape), and C 5575's `for` head/step are carried as the
/// init/`while`/step trio with C's own line on each.
/* C: /* Find the right-to-left image named by RTL in the tool bar images for F.
   C:    Returns IMAGE if RTL is not found.  */  */
#[cfg (feature = "use_gtk")]
unsafe fn find_rtl_image (mut f: *mut frame, mut image: Lisp_Object, rtl: Lisp_Object)
  -> Lisp_Object   // C 5567-5591
{
  use dispextern_unit_names::TOOL_BAR_ITEM_IMAGES;

  let mut i: c_int;                                                     // C 5570
  let mut file: Lisp_Object;                                            // C 5571
  let rtl_name: Lisp_Object;                                            // C 5571

  rtl_name = Ffile_name_nondirectory (rtl);                             // C 5573

  i = 0;                                                                // C 5575 (the `for` head)
  while i < (*f).n_tool_bar_items
    {
      let rtl_image: Lisp_Object = PROP! (f, i, TOOL_BAR_ITEM_IMAGES);   // C 5577
      file = file_for_image (rtl_image);                                 // C 5578 (C's assignment)
      if ! NILP (file)                                                   // C 5578 (C's test)
	{
	  file = calln! (Qfile_name_sans_extension (),                   // C 5580-5581
			 Ffile_name_nondirectory (file));
	  if ! NILP (Fequal (file, rtl_name))                            // C 5582
	    {
	      image = rtl_image;                                        // C 5584
	      break;                                                    // C 5585
	    }
	}
      i += 1;                                                           // C 5575 (the `for` step)
    }

  return image;                                                         // C 5590
}

/// C 5593-5691: `static GtkToolItem *xg_make_tool_item (struct frame *f, GtkWidget *wimage,
/// GtkWidget **wbutton, const char *label, int i, bool horiz, bool text_image)` - build one tool
/// bar item: the `GtkToolItem`, its box (`gtk_box_new` with C 5601-5604's orientation pair), the
/// button, the event box that lets a disabled item still carry a tooltip, GTK3's transparent
/// `GtkCssProvider` on that box, the three conditional packs (image before label, or after it when
/// the item wants text first), the focus/relief/container chain, and then, when there is something
/// to click, the four signal connections plus the frame's data on both the button and the event box.
/// C `static`, `G_CALLBACK`'d at C 5649-5685's four sites, so `unsafe extern "C"` is **not** needed
/// here (the *handlers* are extern; this maker is not) - a plain `unsafe fn`.  C 5634's
/// `GTK_CHECK_VERSION (3, 20, 0)` pair is the `gtk_check_version_ge_3_20` feature (the C 4829
/// shape), C 5612-5616's three concatenated string literals are one Rust literal (C joins them
/// before the call), C 5616's `NULL` and C 5670/5661's `0` are `std::ptr::null_mut ()`, C 5653/5672's
/// `(gpointer) f` is `f as gpointer`, and C 5646-5647's two conversions are `as intptr_t` followed
/// by `as gpointer`.
#[cfg (feature = "use_gtk")]
unsafe fn xg_make_tool_item (f: *mut frame, wimage: *mut GtkWidget, wbutton: *mut *mut GtkWidget,
			     label: *const c_char, i: c_int, horiz: bool, text_image: bool)
  -> *mut GtkToolItem   // C 5593-5691
{
  let ti: *mut GtkToolItem = gtk_tool_item_new ();                      // C 5600
  let vb: *mut GtkWidget = gtk_box_new! (if horiz { GTK_ORIENTATION_HORIZONTAL }   // C 5601-5604
					 else { GTK_ORIENTATION_VERTICAL }, 0);
  let wb: *mut GtkWidget = gtk_button_new ();                           // C 5605
  /* The eventbox is here so we can have tooltips on disabled items.  */
  let weventbox: *mut GtkWidget = gtk_event_box_new ();                 // C 5607

  /* C 5608-5623's `#ifdef HAVE_GTK3`; its `#endif` is C 5623.  */
  #[cfg (feature = "have_gtk3")]
  {
    let css_prov: *mut GtkCssProvider = gtk_css_provider_new ();        // C 5609
    let gsty: *mut GtkStyleContext;                                     // C 5610

    gtk_css_provider_load_from_data (css_prov,                          // C 5612-5616
				     c"GtkEventBox {    background-color: transparent;}".as_ptr (),
				     -1, std::ptr::null_mut ());

    gsty = gtk_widget_get_style_context (weventbox);                    // C 5618
    gtk_style_context_add_provider (gsty,                               // C 5619-5621
				    GTK_STYLE_PROVIDER! (css_prov),
				    GTK_STYLE_PROVIDER_PRIORITY_USER);
    g_object_unref (css_prov as gpointer);                              // C 5622
  }

  gtk_box_set_homogeneous (GTK_BOX! (vb), FALSE);                       // C 5625

  if ! wimage.is_null () && ! text_image                               // C 5627
    { gtk_box_pack_start (GTK_BOX! (vb), wimage, TRUE, TRUE, 0); }      // C 5628
  if ! label.is_null ()                                                 // C 5629
    { gtk_box_pack_start (GTK_BOX! (vb), gtk_label_new (label), TRUE, TRUE, 0); }   // C 5630
  if ! wimage.is_null () && text_image                                  // C 5631
    { gtk_box_pack_start (GTK_BOX! (vb), wimage, TRUE, TRUE, 0); }      // C 5632

  /* C 5634's `#if GTK_CHECK_VERSION (3, 20, 0)`; its `#else` is C 5636-5637.  */
  #[cfg (feature = "gtk_check_version_ge_3_20")]
  { gtk_widget_set_focus_on_click (wb, FALSE); }                        // C 5635
  #[cfg (not (feature = "gtk_check_version_ge_3_20"))]
  { gtk_button_set_focus_on_click (GTK_BUTTON! (wb), FALSE); }          // C 5637
  gtk_button_set_relief (GTK_BUTTON! (wb), GTK_RELIEF_NONE);            // C 5639
  gtk_container_add (GTK_CONTAINER! (wb), vb);                          // C 5640
  gtk_container_add (GTK_CONTAINER! (weventbox), wb);                   // C 5641
  gtk_container_add (GTK_CONTAINER! (ti), weventbox);                   // C 5642

  if ! wimage.is_null () || ! label.is_null ()                          // C 5644
    {
      let ii: intptr_t = i as intptr_t;                                 // C 5646
      let gi: gpointer = ii as gpointer;                                // C 5647

      g_signal_connect! (G_OBJECT! (wb), c"clicked".as_ptr (),          // C 5649-5651
			 xg_tool_bar_callback, gi);

      g_object_set_data (G_OBJECT! (weventbox), XG_FRAME_DATA, f as gpointer);   // C 5653

      /* C 5655's `#ifndef HAVE_GTK3`; its `#endif` is C 5662.  */
      #[cfg (not (feature = "have_gtk3"))]
      {
	/* Catch expose events to overcome an annoying redraw bug, see
	   comment for xg_tool_bar_item_expose_callback.  */
	g_signal_connect! (G_OBJECT! (ti), c"expose-event".as_ptr (),   // C 5658-5661
			   xg_tool_bar_item_expose_callback, std::ptr::null_mut ());
      }
      gtk_tool_item_set_homogeneous (ti, FALSE);                        // C 5663

      /* Callback to save modifier mask (Shift/Control, etc).  GTK makes
	 no distinction based on modifiers in the activate callback,
	 so we have to do it ourselves.  */
      g_signal_connect! (wb, c"button-release-event".as_ptr (),         // C 5668-5670
			 xg_tool_bar_button_cb, std::ptr::null_mut ());

      g_object_set_data (G_OBJECT! (wb), XG_FRAME_DATA, f as gpointer);   // C 5672

      /* Use enter/leave notify to show help.  We use the events
	 rather than the GtkButton specific signals "enter" and
	 "leave", so we can have only one callback.  The event
	 will tell us what kind of event it is.  */
      g_signal_connect! (G_OBJECT! (weventbox), c"enter-notify-event".as_ptr (),   // C 5678-5681
			 xg_tool_bar_help_callback, gi);
      g_signal_connect! (G_OBJECT! (weventbox), c"leave-notify-event".as_ptr (),   // C 5682-5685
			 xg_tool_bar_help_callback, gi);
    }

  if ! wbutton.is_null ()                                               // C 5688
    { *wbutton = wb; }

  return ti;                                                            // C 5690
}

/* C 5692's blank and the three functions between the item maker and `find_icon_from_name`:
   `is_box_type`, `xg_tool_item_stale_p` and `xg_update_tool_bar_sizes` (the definition slice 28's
   `tb_size_cb` was waiting for).  */

/// C 5693-5708: `static bool is_box_type (GtkWidget *vb, bool is_horizontal)` - is the item's box
/// the orientation we want?  Under GTK3 it asks the widget itself (`gtk_orientable_get_orientation`
/// through the `GTK_IS_BOX` test); under GTK2 it asks the type (`GTK_IS_VBOX`/`GTK_IS_HBOX`), which
/// is the same question the interface answers.  C `static`, no address taken, so a plain `unsafe
/// fn`; C 5696's `#ifdef HAVE_GTK3` is the feature pair, and C 5697's `bool ret = 0;` is the port's
/// `false` (PORTING.md 1.3's `bool`/`int` mapping, the `xg_uses_old_file_dialog` row's class).
#[cfg (feature = "use_gtk")]
unsafe fn is_box_type (vb: *mut GtkWidget, is_horizontal: bool) -> bool   // C 5693-5708
{
  /* C 5696's `#ifdef HAVE_GTK3`; its `#else` is C 5705-5707.  */
  #[cfg (feature = "have_gtk3")]
  {
    let mut ret: bool = false;                                          // C 5697
    if GTK_IS_BOX! (vb)                                                 // C 5698
      {
	let ori: GtkOrientation
	  = gtk_orientable_get_orientation (GTK_ORIENTABLE! (vb));       // C 5700
	ret = (ori == GTK_ORIENTATION_HORIZONTAL && is_horizontal)          // C 5701
	  || (ori == GTK_ORIENTATION_VERTICAL && ! is_horizontal);          // C 5702
      }
    return ret;                                                         // C 5704
  }
  #[cfg (not (feature = "have_gtk3"))]
  { return if is_horizontal { GTK_IS_VBOX! (vb) } else { GTK_IS_HBOX! (vb) }; }   // C 5706
}

/// C 5711-5759: `static bool xg_tool_item_stale_p (GtkWidget *wbutton, const char *stock_name,
/// const char *icon_name, const struct image *img, const char *label, bool horiz)` - may this
/// button be reused?  It reads the item's image widget and label (through the two helpers above),
/// compares the name the widget remembers against the one C has (`XG_TOOL_BAR_STOCK_NAME`,
/// `_ICON_NAME`, or the image pointer under `XG_TOOL_BAR_IMAGE_DATA`), then the box's orientation
/// and the label's presence - and updates the label when it is the only thing that changed.  C
/// `static`, no address taken, so a plain `unsafe fn`; C 5722/5729/5736's pointer tests are the
/// port's null checks, C 5726/5733's `const char *` compared against a `gpointer` is `as *const
/// c_char` (P-72 rule 3), C 5741's cairo arm compares `img->cr_data` and C 5745's other arm casts
/// the same `gpointer` to `Pixmap` (C 5744), and the function's three `return 1;`/`return 0;` are
/// `true`/`false` (the `is_box_type` row's class).
#[cfg (feature = "use_gtk")]
unsafe fn xg_tool_item_stale_p (wbutton: *mut GtkWidget, stock_name: *const c_char,
				icon_name: *const c_char, img: *const image,
				label: *const c_char, horiz: bool) -> bool   // C 5711-5759
{
  let mut old: gpointer;                                                // C 5716
  /* C 5717's `GtkWidget *wimage;` is written by C 5719 and read from C 5722 down; borrowck cannot
     see the write through the helper's raw-pointer out-parameter, so the port zeroes it
     (PORTING.md 1.5 - the slice 20 `msl` / slice 27 `width` finding again).  */
  let mut wimage: *mut GtkWidget = std::ptr::null_mut ();               // C 5717
  let vb: *mut GtkWidget = XG_BIN_CHILD! (wbutton);                     // C 5718
  let wlbl: *mut GtkWidget = xg_get_tool_bar_widgets (vb, (&raw mut wimage));   // C 5719

  /* Check if the tool icon matches.  */
  if ! stock_name.is_null () && ! wimage.is_null ()                     // C 5722
    {
      old = g_object_get_data (G_OBJECT! (wimage),                      // C 5724-5725
			       XG_TOOL_BAR_STOCK_NAME.as_ptr ());
      if old.is_null () || strcmp (old as *const c_char, stock_name) != 0   // C 5726
	{ return true; }                                                // C 5727
    }
  else if ! icon_name.is_null () && ! wimage.is_null ()                 // C 5729
    {
      old = g_object_get_data (G_OBJECT! (wimage),                      // C 5731-5732
			       XG_TOOL_BAR_ICON_NAME.as_ptr ());
      if old.is_null () || strcmp (old as *const c_char, icon_name) != 0   // C 5733
	{ return true; }                                                // C 5734
    }
  else if ! wimage.is_null ()                                           // C 5736
    {
      let gold_img: gpointer = g_object_get_data (G_OBJECT! (wimage),   // C 5738-5739
						  XG_TOOL_BAR_IMAGE_DATA.as_ptr ());
      /* C 5740's `#ifdef USE_CAIRO`; its `#else` is C 5743-5747.  */
      #[cfg (feature = "use_cairo")]
      {
	if gold_img != (*img).cr_data                                   // C 5741
	  { return true; }                                              // C 5742
      }
      #[cfg (not (feature = "use_cairo"))]
      {
	let old_img: Pixmap = gold_img as Pixmap;                       // C 5744
	if old_img != (*img).pixmap                                     // C 5745
	  { return true; }                                              // C 5746
      }
    }

  /* Check button configuration and label.  */
  if is_box_type (vb, horiz)                                            // C 5751
      || (if ! label.is_null () { wlbl.is_null () } else { ! wlbl.is_null () })   // C 5752
    { return true; }                                                    // C 5753

  /* Ensure label is correct.  */
  if ! label.is_null () && ! wlbl.is_null ()                            // C 5756
    { gtk_label_set_text (GTK_LABEL! (wlbl), label); }                  // C 5757
  return false;                                                         // C 5758
}

/// C 5761-5810: `static bool xg_update_tool_bar_sizes (struct frame *f)` - measure the bar and tell
/// the frame how much room it takes: read the widget's preferred size, ask its *container* for the
/// position (`position` out of the hbox or the vbox), put the width or the height - scaled - into
/// the matching one of C's four frame slots, and if any of them moved, zero all four and write the
/// new values, answering `true` so the caller resizes the frame.  **This is the definition slice
/// 28's `tb_size_cb` waits for** (P-91 \u2463's site closes here).  C `static` and called only from
/// C 5517, so a plain `unsafe fn`.  C 5765's uninitialised `GtkRequisition req` is the port's zeroed
/// record (PORTING.md 1.5, the C 4197 shape), C 5773/5784's uninitialised `int pos` is zeroed for
/// the same reason (the call writes it through `&raw mut`), C 5776/5787's varargs tail ends with
/// `std::ptr::null::<c_char> ()` (the C 4805 shape), C 5799-5800's chained assignment is four
/// statements, and C 5771's `x->toolbar_in_hbox` is the arm pair slice 28's writes used (Owed 11).
#[cfg (feature = "use_gtk")]
unsafe fn xg_update_tool_bar_sizes (f: *mut frame) -> bool   // C 5761-5810
{
  /* C 5764's `f->output_data.xp`: the `#[cfg]` pair is C 35/38's `#define xp`.  */
  #[cfg (not (feature = "have_pgtk"))]
  let x: *mut xp_output = (*f).output_data.x as *mut xp_output;         // C 5764
  #[cfg (feature = "have_pgtk")]
  let x: *mut xp_output = (*f).output_data.pgtk as *mut xp_output;      // C 5764
  let mut req: GtkRequisition = GtkRequisition { width: 0, height: 0 };   // C 5765
  let mut nl: c_int = 0;                                                // C 5766
  let mut nr: c_int = 0;
  let mut nt: c_int = 0;
  let mut nb: c_int = 0;
  let top_widget: *mut GtkWidget = (*x).toolbar_widget;                 // C 5767
  let scale: c_int = xg_get_scale (f);                                  // C 5768

  gtk_widget_get_preferred_size (GTK_WIDGET! (top_widget), std::ptr::null_mut (),
				 (&raw mut req));                       // C 5770
  /* C 5771's `x->toolbar_in_hbox`: the arm pair (the `#[cfg]` on the local is the read's, and the
     pgtk arm goes through the record's storage unit - Owed 11's two bits).  */
  #[cfg (not (feature = "have_pgtk"))]
  let in_hbox: bool = (*x).toolbar_in_hbox;                             // C 5771
  #[cfg (feature = "have_pgtk")]
  let in_hbox: bool = pgtk_output_bits! (toolbar_in_hbox, x);            // C 5771
  if in_hbox                                                            // C 5771
    {
      let mut pos: c_int = 0;                                           // C 5773
      gtk_container_child_get (GTK_CONTAINER! ((*x).hbox_widget),       // C 5774-5776
			       top_widget,
			       c"position".as_ptr (), (&raw mut pos),
			       std::ptr::null::<c_char> ());
      if pos == 0                                                       // C 5777
	{ nl = req.width * scale; }                                     // C 5778
      else
	{ nr = req.width * scale; }                                     // C 5780
    }
  else
    {
      let mut pos: c_int = 0;                                           // C 5784
      gtk_container_child_get (GTK_CONTAINER! ((*x).vbox_widget),       // C 5785-5787
			       top_widget,
			       c"position".as_ptr (), (&raw mut pos),
			       std::ptr::null::<c_char> ());
      if pos == 0 || (pos == 1 && ! (*x).menubar_widget.is_null ())     // C 5788
	{ nt = req.height * scale; }                                    // C 5789
      else
	{ nb = req.height * scale; }                                    // C 5791
    }

  if nl != FRAME_TOOLBAR_LEFT_WIDTH! (f)                                // C 5794
      || nr != FRAME_TOOLBAR_RIGHT_WIDTH! (f)                           // C 5795
      || nt != FRAME_TOOLBAR_TOP_HEIGHT! (f)                            // C 5796
      || nb != FRAME_TOOLBAR_BOTTOM_HEIGHT! (f)                         // C 5797
    {
      FRAME_TOOLBAR_RIGHT_WIDTH! (f) = 0;                               // C 5799-5800
      FRAME_TOOLBAR_LEFT_WIDTH! (f) = 0;
      FRAME_TOOLBAR_TOP_HEIGHT! (f) = 0;
      FRAME_TOOLBAR_BOTTOM_HEIGHT! (f) = 0;
      FRAME_TOOLBAR_LEFT_WIDTH! (f) = nl;                               // C 5801
      FRAME_TOOLBAR_RIGHT_WIDTH! (f) = nr;                              // C 5802
      FRAME_TOOLBAR_TOP_HEIGHT! (f) = nt;                               // C 5803
      FRAME_TOOLBAR_BOTTOM_HEIGHT! (f) = nb;                            // C 5804

      return true;                                                      // C 5806
    }
  else
    { return false; }                                                   // C 5809
}

/* C 5811's blank and `find_icon_from_name` - the name resolver `update_frame_tool_bar` (C 5851, the
   next slice) calls at C 6001/6009.  */

/// C 5812-5846: `static char *find_icon_from_name (char *name, GtkIconTheme *icon_theme,
/// char **icon_name)` - decide what `name` is: the `"n:"` prefix C 5821 tests is the "this is
/// already an icon name" marker (then the rest must exist in the theme or the pair is dropped), a
/// plain name is looked up as a stock id first under GTK2 and as an icon name under both, and
/// anything left over comes back as `NULL` with `*icon_name` cleared.  C `static`, no address
/// taken, so a plain `unsafe fn`; `name` is a parameter C writes (C 5824/5837/5841), so it is
/// `mut`, and C 5812's `char *` is `*mut c_char`.  C 5821's two character tests are byte constants
/// (the C 2349 shape), C 5823's `name + 2` is `name.offset (2)`, and C 5818's `GtkStockItem
/// stock_item;` is only ever passed by address, so it is `std::mem::zeroed ()` (PORTING.md 1.5).
///
/// **C 5830-5833's `#ifndef HAVE_GTK3` is a middle arm of an `if`/`else if` chain**, which Rust
/// cannot gate in place (a `#[cfg]` has no `else if` form): the GTK2 face's chain has three
/// `else`-arms and the GTK3 face's two, so the port writes the chain **once per face** inside the
/// two `#[cfg]` blocks below - the arm-chooser shape this file uses for C 35/38's `#define xp`, with
/// the first arm then carried twice.  The `gtk_stock_lookup` arm's `stock_item` is declared in the
/// same `#[cfg]` block as its one user.
/* C: static char *
   C: find_icon_from_name (char *name,
   C:                      GtkIconTheme *icon_theme,
   C:                      char **icon_name)  */
#[cfg (feature = "use_gtk")]
unsafe fn find_icon_from_name (mut name: *mut c_char, icon_theme: *mut GtkIconTheme,
			       icon_name: *mut *mut c_char) -> *mut c_char   // C 5812-5846
{
  /* C 5830's `#ifndef HAVE_GTK3`; its `#endif` is C 5833.  The two faces' chains, C's own order.  */
  #[cfg (not (feature = "have_gtk3"))]
  {
    /* C 5817-5819's `#ifndef HAVE_GTK3` local: `GtkStockItem stock_item;` (address only).  */
    let mut stock_item: GtkStockItem = std::mem::zeroed ();             // C 5818

    if *name == b'n' as c_char && *name.offset (1) == b':' as c_char     // C 5821
      {
	*icon_name = name.offset (2);                                   // C 5823
	name = std::ptr::null_mut ();                                   // C 5824

	if gtk_icon_theme_has_icon (icon_theme, *icon_name) == 0        // C 5826
	  { *icon_name = std::ptr::null_mut (); }                       // C 5827
      }
    else if gtk_stock_lookup (name, (&raw mut stock_item)) != 0          // C 5831
      { *icon_name = std::ptr::null_mut (); }                            // C 5832
    else if gtk_icon_theme_has_icon (icon_theme, name) != 0              // C 5834
      {
	*icon_name = name;                                              // C 5836
	name = std::ptr::null_mut ();                                   // C 5837
      }
    else
      {
	name = std::ptr::null_mut ();                                   // C 5841
	*icon_name = std::ptr::null_mut ();                             // C 5842
      }
  }
  #[cfg (feature = "have_gtk3")]
  {
    if *name == b'n' as c_char && *name.offset (1) == b':' as c_char     // C 5821
      {
	*icon_name = name.offset (2);                                   // C 5823
	name = std::ptr::null_mut ();                                   // C 5824

	if gtk_icon_theme_has_icon (icon_theme, *icon_name) == 0        // C 5826
	  { *icon_name = std::ptr::null_mut (); }                       // C 5827
      }
    else if gtk_icon_theme_has_icon (icon_theme, name) != 0              // C 5834
      {
	*icon_name = name;                                              // C 5836
	name = std::ptr::null_mut ();                                   // C 5837
      }
    else
      {
	name = std::ptr::null_mut ();                                   // C 5841
	*icon_name = std::ptr::null_mut ();                             // C 5842
      }
  }

  return name;                                                          // C 5845
}

/* C 5847-5848's blanks and C 5849-5850's comment above `update_frame_tool_bar`, carried as C's own
   text, then C 5851-6162: the tool bar's rebuild - the largest single item left in this file, and
   the first one in it with a C `continue` inside a C `for` loop.  */

/* C: /* Update the tool bar for frame F.  Add new buttons and remove old.  */  */

/* C: frame.h 1667-1672: `INLINE struct image * IMAGE_FROM_ID (struct frame *f, int id) { eassert (0
   <= id && id < FRAME_IMAGE_CACHE (f)->used); return FRAME_IMAGE_CACHE (f)->images[id]; }` - the
   macro `src/image.rs` 2173 spells for its own unit; this unit's copy (the `src/xwidget.rs` 2957
   shape) keeps C's body and its `image_cache` record, which `include/dispextern.rs` 2591 carries.  */
#[cfg (feature = "use_gtk")]
macro_rules! IMAGE_FROM_ID {
  ($f:expr, $id:expr) =>
    {
      ({
	eassert! (0 <= $id && ($id as isize) < (*(FRAME_IMAGE_CACHE! ($f) as *mut image_cache)).used);
	(*(*(FRAME_IMAGE_CACHE! ($f) as *mut image_cache)).images.offset ($id as isize))
      })
    };
}

/// C 5851-6162: `void update_frame_tool_bar (struct frame *f)` - the tool bar's one entry point
/// (gtkutil.h 158 declares it, so C's non-`static` rule gives it `#[unsafe(no_mangle)]` with the C
/// ABI): bail out when the frame has no outer widget, read the button margin (with C 5895-5896's
/// "default for GTK is zero" adjustment), create the bar on first use, then walk
/// `f->tool_bar_items` and make each item - separator or button - and finally drop the items the
/// frame no longer needs and resize.
///
/// **The C `for` head, and its three `continue`s.**  C 5933 is
/// `for (i = j = 0; i < f->n_tool_bar_items; ++i)` and the body C 5968/5988/6059 `continue`s from
/// three places.  The port keeps the `while` spelling - so C's *re-evaluated* bound stays
/// re-evaluated, which a Rust `for i in 0..n` would fix at loop entry (the body calls into Lisp at
/// C 5993) - and therefore writes C's step **at each `continue`** (`{ i += 1; continue; }`), the
/// `src/fontset.rs` 1490 shape for the same reason.  C 6134's `#undef PROP` has no Rust counterpart
/// (a `macro_rules!` is scoped by its module and cannot be undefined), so it is carried as a comment.
///
/// **The five version folds inside**: C 5870-5873 (`HAVE_PGTK`), C 6049-6053 (`USE_CAIRO` vs the
/// pixmap arm), C 6087-6091 (GTK3's `gtk_image_new_from_icon_name` vs GTK2's `_from_stock`),
/// C 6107-6111 (the third argument of `g_object_set_data`) and C 6115-6125
/// (`GTK_CHECK_VERSION (3, 14, 0)`: the four margin setters vs `gtk_misc_set_padding`).  C 6106-6112
/// and C 6092-6094's `g_object_set_data_full` are the two places the port casts C's function
/// pointer (`(GDestroyNotify) xfree` is `Some (xfree)`, the same once-cast shape P-27 records for
/// `GCallback`).
///
/// **Use-site declarations and one macro copy** (Owed 18's class - non-`static` definitions in
/// other units, or a macro another unit's text owns): `valid_image_p`, `lookup_image` and
/// `prepare_image_for_display` are `image.c`'s, declared at the end of this slice, and
/// `IMAGE_FROM_ID` (frame.h 1667-1672) is a macro `src/image.rs` 2173 carries for its own unit, so
/// its copy stands here under this unit's gate.
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn update_frame_tool_bar (f: *mut frame)   // C 5851-6162
{
  use dispextern_unit_names::{TOOL_BAR_ITEM_ENABLED_P, TOOL_BAR_ITEM_IMAGES, TOOL_BAR_ITEM_LABEL,
			      TOOL_BAR_ITEM_RTL_IMAGE, TOOL_BAR_ITEM_SELECTED_P,
			      TOOL_BAR_ITEM_TYPE, TOOL_BAR_ITEM_VERT_ONLY};

  let mut i: c_int;                                                     // C 5854
  let mut j: c_int;
  /* C 5855's `f->output_data.xp`: the `#[cfg]` pair is C 35/38's `#define xp`.  */
  #[cfg (not (feature = "have_pgtk"))]
  let x: *mut xp_output = (*f).output_data.x as *mut xp_output;         // C 5855 (`xp` = `x`)
  #[cfg (feature = "have_pgtk")]
  let x: *mut xp_output = (*f).output_data.pgtk as *mut xp_output;      // C 5855 (`xp` = `pgtk`)
  let mut hmargin: c_int = 0;                                           // C 5856
  let mut vmargin: c_int = 0;
  let wtoolbar: *mut GtkToolbar;                                        // C 5857
  let mut ti: *mut GtkToolItem;                                         // C 5858
  let dir: GtkTextDirection;                                            // C 5859
  let style: Lisp_Object;                                               // C 5860
  let mut text_image: bool;                                             // C 5861
  let mut horiz: bool;
  let tbinfo: *mut xg_frame_tb_info;                                    // C 5862
  let screen: *mut GdkScreen;                                           // C 5863
  let icon_theme: *mut GtkIconTheme;                                    // C 5864


  if FRAME_GTK_WIDGET! (f).is_null ()                                   // C 5867
    { return; }                                                         // C 5868

  /* C 5870-5873's `#ifdef HAVE_PGTK`.  */
  #[cfg (feature = "have_pgtk")]
  {
    if FRAME_GTK_OUTER_WIDGET! (f).is_null ()                           // C 5871
      { return; }                                                       // C 5872
  }

  block_input ();                                                       // C 5875

  if RANGED_FIXNUMP (1, Vtool_bar_button_margin, INT_MAX as EMACS_INT)   // C 5877
    {
      hmargin = XFIXNAT (Vtool_bar_button_margin) as c_int;             // C 5879
      vmargin = XFIXNAT (Vtool_bar_button_margin) as c_int;             // C 5880
    }
  else if CONSP (Vtool_bar_button_margin)                               // C 5882
    {
      if RANGED_FIXNUMP (1, XCAR (Vtool_bar_button_margin), INT_MAX as EMACS_INT)   // C 5884
	{ hmargin = XFIXNAT (XCAR (Vtool_bar_button_margin)) as c_int; }   // C 5885

      if RANGED_FIXNUMP (1, XCDR (Vtool_bar_button_margin), INT_MAX as EMACS_INT)   // C 5887
	{ vmargin = XFIXNAT (XCDR (Vtool_bar_button_margin)) as c_int; }   // C 5888
    }

  /* The natural size (i.e. when GTK uses 0 as margin) looks best,
     so take DEFAULT_TOOL_BAR_BUTTON_MARGIN to mean "default for GTK",
     i.e. zero.  This means that margins less than
     DEFAULT_TOOL_BAR_BUTTON_MARGIN has no effect.  */
  hmargin = max (0, hmargin - DEFAULT_TOOL_BAR_BUTTON_MARGIN);          // C 5895
  vmargin = max (0, vmargin - DEFAULT_TOOL_BAR_BUTTON_MARGIN);          // C 5896

  if (*x).toolbar_widget.is_null ()                                     // C 5898
    { xg_create_tool_bar (f); }                                         // C 5899

  wtoolbar = GTK_TOOLBAR! ((*x).toolbar_widget);                        // C 5901
  dir = gtk_widget_get_direction (GTK_WIDGET! (wtoolbar));              // C 5902

  style = Ftool_bar_get_system_style ();                                // C 5904
  screen = gtk_widget_get_screen (GTK_WIDGET! (wtoolbar));              // C 5905
  icon_theme = gtk_icon_theme_get_for_screen (screen);                  // C 5906

  /* Are we up to date? */
  tbinfo = g_object_get_data (G_OBJECT! (FRAME_GTK_OUTER_WIDGET! (f)),   // C 5909-5910
			      TB_INFO_KEY.as_ptr ()) as *mut xg_frame_tb_info;

  if ! NILP ((*tbinfo).last_tool_bar) && ! NILP ((*f).tool_bar_items)    // C 5912
      && (*tbinfo).n_last_items == (*f).n_tool_bar_items                // C 5913
      && (*tbinfo).hmargin == hmargin && (*tbinfo).vmargin == vmargin   // C 5914
      && (*tbinfo).dir == dir                                           // C 5915
      && ! NILP (Fequal ((*tbinfo).style, style))                       // C 5916
      && ! NILP (Fequal ((*tbinfo).last_tool_bar, (*f).tool_bar_items))   // C 5917
    {
      unblock_input ();                                                 // C 5919
      return;                                                           // C 5920
    }

  (*tbinfo).last_tool_bar = (*f).tool_bar_items;                        // C 5923
  (*tbinfo).n_last_items = (*f).n_tool_bar_items;                       // C 5924
  (*tbinfo).style = style;                                              // C 5925
  (*tbinfo).hmargin = hmargin;                                          // C 5926
  (*tbinfo).vmargin = vmargin;                                          // C 5927
  (*tbinfo).dir = dir;                                                  // C 5928

  text_image = EQ (style, Qtext_image_horiz ());                        // C 5930
  horiz = EQ (style, Qboth_horiz ()) || text_image;                     // C 5931

  j = 0;                                                                // C 5933 (the `for` head)
  i = 0;
  while i < (*f).n_tool_bar_items
    {
      let enabled_p: bool = ! NILP (PROP! (f, i, TOOL_BAR_ITEM_ENABLED_P));   // C 5935
      let selected_p: bool = ! NILP (PROP! (f, i, TOOL_BAR_ITEM_SELECTED_P));   // C 5936
      let mut idx: c_int;                                               // C 5937
      let mut img_id: ptrdiff_t;                                        // C 5938
      let mut icon_size: c_int = 0;                                     // C 5939
      let mut img: *mut image = std::ptr::null_mut ();                  // C 5940
      let mut image: Lisp_Object;                                       // C 5941
      let mut stock: Lisp_Object = Qnil ();                             // C 5942
      let mut stock_name: *mut c_char = std::ptr::null_mut ();          // C 5943
      let mut icon_name: *mut c_char = std::ptr::null_mut ();           // C 5944
      let mut rtl: Lisp_Object;                                         // C 5945
      let mut wbutton: *mut GtkWidget = std::ptr::null_mut ();          // C 5946
      let specified_file: Lisp_Object;                                  // C 5947
      let vert_only: bool = ! NILP (PROP! (f, i, TOOL_BAR_ITEM_VERT_ONLY));   // C 5948
      let label: Lisp_Object                                            // C 5949-5952
	= if EQ (style, Qimage ()) || (vert_only && horiz) { Qnil () }
	  else { PROP! (f, i, TOOL_BAR_ITEM_LABEL) };

      ti = gtk_toolbar_get_nth_item (wtoolbar, j);                      // C 5954

      /* If this is a separator, use a gtk separator item.  */
      if EQ (PROP! (f, i, TOOL_BAR_ITEM_TYPE), Qt ())                   // C 5957
	{
	  if ti.is_null () || ! GTK_IS_SEPARATOR_TOOL_ITEM! (ti)        // C 5959
	    {
	      if ! ti.is_null ()                                        // C 5961
		{
		  gtk_container_remove (GTK_CONTAINER! (wtoolbar),      // C 5962
					GTK_WIDGET! (ti));              // C 5963
		}
	      ti = gtk_separator_tool_item_new ();                      // C 5964
	      gtk_toolbar_insert (wtoolbar, ti, j);                     // C 5965
	    }
	  j += 1;                                                       // C 5967
	  i += 1; continue;                                             // C 5968 (plus C 5933's step)
	}

      /* Otherwise, the tool-bar item is an ordinary button.  */

      if ! ti.is_null () && GTK_IS_SEPARATOR_TOOL_ITEM! (ti)            // C 5973
	{
	  gtk_container_remove (GTK_CONTAINER! (wtoolbar), GTK_WIDGET! (ti));   // C 5975
	  ti = std::ptr::null_mut ();                                   // C 5976
	}

      if ! ti.is_null () { wbutton = XG_BIN_CHILD! (XG_BIN_CHILD! (ti)); }   // C 5979

      /* Ignore invalid image specifications.  */
      image = PROP! (f, i, TOOL_BAR_ITEM_IMAGES);                       // C 5982
      if ! valid_image_p (image)                                        // C 5983
	{
	  if ! ti.is_null ()                                            // C 5985
	    {
	      gtk_container_remove (GTK_CONTAINER! (wtoolbar),          // C 5986
				    GTK_WIDGET! (ti));                  // C 5987
	    }
	  i += 1; continue;                                             // C 5988 (plus C 5933's step)
	}

      specified_file = file_for_image (image);                          // C 5991
      if ! NILP (specified_file) && ! NILP (Ffboundp (Qx_gtk_map_stock ()))   // C 5992
	{ stock = calln! (Qx_gtk_map_stock (), specified_file); }       // C 5993

      if CONSP (stock)                                                  // C 5995
	{
	  let mut tem: Lisp_Object;                                     // C 5997
	  tem = stock;                                                  // C 5998 (the `for` head)
	  while CONSP (tem)
	    {
	      if ! NILP (tem) && STRINGP (XCAR (tem))                   // C 5999
		{
		  stock_name = find_icon_from_name (SSDATA (XCAR (tem)),   // C 6001-6002
						    icon_theme,
						    (&raw mut icon_name));   // C 6003
		  if ! stock_name.is_null () || ! icon_name.is_null () { break; }   // C 6004
		}
	      tem = XCDR (tem);                                         // C 5998 (the `for` step)
	    }
	}
      else if STRINGP (stock)                                           // C 6007
	{
	  stock_name = find_icon_from_name (SSDATA (stock),             // C 6009-6010
					    icon_theme,
					    (&raw mut icon_name));      // C 6011
	}

      if ! stock_name.is_null () || ! icon_name.is_null ()              // C 6014
	{ icon_size = gtk_toolbar_get_icon_size (wtoolbar); }           // C 6015

      if stock_name.is_null () && icon_name.is_null ()                  // C 6017
	{
	  /* No stock image, or stock item not known.  Try regular
	     image.  If image is a vector, choose it according to the
	     button state.  */
	  /* C 6022-6024's condition assigns `rtl` in the middle of itself; the port keeps C's
	     short-circuit with the block-expression spelling `src/alloc.rs` 6318 uses.  */
	  if dir == GTK_TEXT_DIR_RTL                                    // C 6022
	      && { rtl = PROP! (f, i, TOOL_BAR_ITEM_RTL_IMAGE); ! NILP (rtl) }   // C 6023
	      && STRINGP (rtl)                                          // C 6024
	    { image = find_rtl_image (f, image, rtl); }                 // C 6025

	  if VECTORP (image)                                            // C 6027
	    {
	      if enabled_p                                              // C 6029
		{
		  idx = if selected_p { TOOL_BAR_IMAGE_ENABLED_SELECTED }   // C 6030-6031
			else { TOOL_BAR_IMAGE_ENABLED_DESELECTED };     // C 6032
		}
	      else
		{
		  idx = if selected_p { TOOL_BAR_IMAGE_DISABLED_SELECTED }   // C 6034-6035
			else { TOOL_BAR_IMAGE_DISABLED_DESELECTED };    // C 6036
		}

	      eassert! (ASIZE (image) >= idx as isize);                 // C 6038
	      image = AREF (image, idx as isize);                       // C 6039
	    }
	  else
	    { idx = -1; }                                               // C 6042

	  img_id = lookup_image (f, image, -1);                         // C 6044
	  img = IMAGE_FROM_ID! (f, img_id);                             // C 6045
	  prepare_image_for_display (f, img);                           // C 6046

	  /* C 6049-6053's `#ifdef USE_CAIRO`: the load-failure test's second operand.  */
	  let load_failed: bool = (*img).load_failed_p;                  // C 6048
	  #[cfg (feature = "use_cairo")]
	  let img_missing: bool = (*img).cr_data.is_null ();             // C 6050
	  #[cfg (not (feature = "use_cairo"))]
	  let img_missing: bool = (*img).pixmap == None;                 // C 6052
	  if load_failed || img_missing
	    {
	      if ! ti.is_null ()                                        // C 6056
		{
		  gtk_container_remove (GTK_CONTAINER! (wtoolbar),      // C 6057
					GTK_WIDGET! (ti));              // C 6058
		}
	      i += 1; continue;                                         // C 6059 (plus C 5933's step)
	    }
	}

      /* If there is an existing widget, check if it's stale; if so,
	 remove it and make a new tool item from scratch.  */
      if ! ti.is_null ()                                                // C 6065
	  && xg_tool_item_stale_p (wbutton, stock_name, icon_name, img,   // C 6065-6066
				   if NILP (label) { std::ptr::null () }   // C 6067
				   else if STRINGP (label) { SSDATA (label) }   // C 6068
				   else { c"".as_ptr () },
				   horiz)                               // C 6069
	{
	  gtk_container_remove (GTK_CONTAINER! (wtoolbar),              // C 6071
				GTK_WIDGET! (ti));                      // C 6072
	  ti = std::ptr::null_mut ();                                   // C 6073
	}

      if ti.is_null ()                                                  // C 6076
	{
	  let mut w: *mut GtkWidget;                                    // C 6078

	  /* Save the image so we can see if an update is needed the
	     next time we call xg_tool_item_match_p.  */
	  if EQ (style, Qtext ())                                       // C 6082
	    { w = std::ptr::null_mut (); }                              // C 6083
	  else if ! stock_name.is_null ()                               // C 6084
	    {
	      /* C 6087's `#ifdef HAVE_GTK3`; its `#else` is C 6089-6090.  */
	      #[cfg (feature = "have_gtk3")]
	      { w = gtk_image_new_from_icon_name (stock_name, icon_size); }   // C 6088
	      #[cfg (not (feature = "have_gtk3"))]
	      { w = gtk_image_new_from_stock (stock_name, icon_size); }   // C 6090
	      g_object_set_data_full (G_OBJECT! (w), XG_TOOL_BAR_STOCK_NAME.as_ptr (),   // C 6092-6093
				      xstrdup (stock_name) as gpointer,   // C 6093
				      /* C 6094's `(GDestroyNotify) xfree`: the cast is
					 a type ascription here, at its own argument.  */
				      { let destroy: GDestroyNotify = Some (xfree); destroy });   // C 6094
	    }
	  else if ! icon_name.is_null ()                                // C 6096
	    {
	      w = gtk_image_new_from_icon_name (icon_name, icon_size);   // C 6098
	      g_object_set_data_full (G_OBJECT! (w), XG_TOOL_BAR_ICON_NAME.as_ptr (),   // C 6099-6100
				      xstrdup (icon_name) as gpointer,    // C 6100
				      { let destroy: GDestroyNotify = Some (xfree); destroy });   // C 6101
	    }
	  else
	    {
	      w = xg_get_image_for_pixmap (f, img, (*x).widget, std::ptr::null_mut ());   // C 6105
	      /* C 6107-6111's third argument: the cairo arm passes `img->cr_data`, the other casts
		 `img->pixmap`.  */
	      #[cfg (feature = "use_cairo")]
	      {
		g_object_set_data (G_OBJECT! (w), XG_TOOL_BAR_IMAGE_DATA.as_ptr (),   // C 6106
				   (*img).cr_data);                      // C 6108
	      }
	      #[cfg (not (feature = "use_cairo"))]
	      {
		g_object_set_data (G_OBJECT! (w), XG_TOOL_BAR_IMAGE_DATA.as_ptr (),   // C 6106
				   (*img).pixmap as gpointer);           // C 6110
	      }
	    }

	  /* C 6115's `#if GTK_CHECK_VERSION (3, 14, 0)`; its `#else` is C 6123-6124.  */
	  #[cfg (feature = "gtk_check_version_ge_3_14")]
	  {
	    if ! w.is_null ()                                           // C 6116
	      {
		gtk_widget_set_margin_start (w, hmargin);               // C 6118
		gtk_widget_set_margin_end (w, hmargin);                 // C 6119
		gtk_widget_set_margin_top (w, vmargin);                 // C 6120
		gtk_widget_set_margin_bottom (w, vmargin);              // C 6121
	      }
	  }
	  #[cfg (not (feature = "gtk_check_version_ge_3_14"))]
	  {
	    if ! w.is_null ()                                           // C 6124
	      { gtk_misc_set_padding (GTK_MISC! (w), hmargin, vmargin); }   // C 6124
	  }
	  ti = xg_make_tool_item (f, w, (&raw mut wbutton),             // C 6126
				  if NILP (label) { std::ptr::null () }   // C 6127
				  else if STRINGP (label) { SSDATA (label) }   // C 6128
				  else { c"".as_ptr () },               // C 6129
				  i, horiz, text_image);                // C 6130
	  gtk_toolbar_insert (wtoolbar, ti, j);                         // C 6131
	}

      /* C 6134: `#undef PROP` - a `macro_rules!` has no `#undef` (the slice note above).  */

      gtk_widget_set_sensitive (wbutton, enabled_p as gboolean);        // C 6136
      j += 1;                                                           // C 6137
      i += 1;                                                           // C 5933 (the `for` step)
    }

  /* Remove buttons not longer needed.  */
  loop                                                                  // C 6141-6146
    {
      ti = gtk_toolbar_get_nth_item (wtoolbar, j);                      // C 6143
      if ! ti.is_null ()                                                // C 6144
	{ gtk_container_remove (GTK_CONTAINER! (wtoolbar), GTK_WIDGET! (ti)); }   // C 6145
      if ti.is_null () { break; }                                       // C 6146
    }

  if (*f).n_tool_bar_items != 0                                         // C 6148
    {
      /* C 6150's `x->toolbar_is_packed`: the arm pair (Owed 11's bit).  */
      #[cfg (not (feature = "have_pgtk"))]
      let packed: bool = (*x).toolbar_is_packed;                        // C 6150
      #[cfg (feature = "have_pgtk")]
      let packed: bool = pgtk_output_bits! (toolbar_is_packed, x);      // C 6150
      if ! packed
	{ xg_pack_tool_bar (f, FRAME_TOOL_BAR_POSITION (f)); }          // C 6151
      gtk_widget_show_all ((*x).toolbar_widget);                        // C 6152
      if xg_update_tool_bar_sizes (f)                                  // C 6153
	{ adjust_frame_size (f, -1, -1, 2, false, Qtool_bar_lines ()); }   // C 6154
    }

  /* Set this regardless of whether a tool bar was made or not.  It's
     needed for 'frame-inhibit-implied-resize' to work on GTK.  */
  (*f).tool_bar_resized = true;                                         // C 6159

  unblock_input ();                                                     // C 6161
}

/* The three `image.c` definitions C 5983/6044/6046 calls are non-`static` there (`src/image.rs`
   2100/4971/2793 carry them with `#[unsafe(no_mangle)]`), and no mirror in this unit's graph has a
   row, so they stand at the use site under this unit's gate - Owed 18's class, the
   `x_x_to_emacs_modifiers` shape.  */
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  pub fn valid_image_p (object: Lisp_Object) -> bool;                   // dispextern.h 3755
  pub fn lookup_image (f: *mut frame, spec: Lisp_Object, face_id: c_int) -> ptrdiff_t;   // dispextern.h 3757
  pub fn prepare_image_for_display (f: *mut frame, img: *mut image);    // dispextern.h 3756
}

/* C 6163's blank, C 6164-6165's comment above `free_frame_tool_bar`, and the "Initializing"
   section's opening: `free_frame_tool_bar`, `xg_change_toolbar_position` and `xg_initialize`.  */

/* C: /* Deallocate all resources for the tool bar on frame F.
   C:    Remove the tool bar.  */  */

/// C 6167-6209: `void free_frame_tool_bar (struct frame *f)` - give the tool bar back: take it out
/// of its box when it was packed, otherwise destroy the widget, then clear the frame's four toolbar
/// slots (C 6192-6193's chained assignments, four statements here), free the `xg_frame_tb_info`
/// record the outer widget holds, drop that data and ask for a frame resize.  Non-`static`
/// (gtkutil.h 157 declares it, `xterm.c` calls it), so `#[unsafe(no_mangle)]` with the C ABI.  C
/// 6170's `f->output_data.xp` is the file's `#[cfg]` pair, C 6178/6180/6191's two `bool_bf` members
/// are the arm pair (Owed 11's bits - the X arm writes C's names, the pgtk arm goes through
/// `pgtk_output_bits!`), and C 6205's `0` is `adjust_frame_size`'s `bool pretend` (the C 4231
/// class), written `false`.
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn free_frame_tool_bar (f: *mut frame)   // C 6167-6209
{
  /* C 6170's `f->output_data.xp`: the `#[cfg]` pair is C 35/38's `#define xp`.  */
  #[cfg (not (feature = "have_pgtk"))]
  let x: *mut xp_output = (*f).output_data.x as *mut xp_output;         // C 6170
  #[cfg (feature = "have_pgtk")]
  let x: *mut xp_output = (*f).output_data.pgtk as *mut xp_output;      // C 6170

  if ! (*x).toolbar_widget.is_null ()                                   // C 6172
    {
      let tbinfo: *mut xg_frame_tb_info;                                // C 6174
      let top_widget: *mut GtkWidget = (*x).toolbar_widget;             // C 6175

      block_input ();                                                   // C 6177
      /* C 6178's `x->toolbar_is_packed`: the bit's read (Owed 11).  */
      #[cfg (not (feature = "have_pgtk"))]
      let packed: bool = (*x).toolbar_is_packed;                        // C 6178
      #[cfg (feature = "have_pgtk")]
      let packed: bool = pgtk_output_bits! (toolbar_is_packed, x);      // C 6178
      if packed
	{
	  /* C 6180's `x->toolbar_in_hbox`: the second bit.  */
	  #[cfg (not (feature = "have_pgtk"))]
	  let in_hbox: bool = (*x).toolbar_in_hbox;                     // C 6180
	  #[cfg (feature = "have_pgtk")]
	  let in_hbox: bool = pgtk_output_bits! (toolbar_in_hbox, x);   // C 6180
	  if in_hbox
	    {
	      gtk_container_remove (GTK_CONTAINER! ((*x).hbox_widget),   // C 6181
				    top_widget);                        // C 6182
	    }
	  else
	    {
	      gtk_container_remove (GTK_CONTAINER! ((*x).vbox_widget),   // C 6184
				    top_widget);                        // C 6185
	    }
	}
      else
	{ gtk_widget_destroy ((*x).toolbar_widget); }                    // C 6188

      (*x).toolbar_widget = std::ptr::null_mut ();                       // C 6190
      /* C 6191's `x->toolbar_is_packed = false;`: the bit's write.  */
      #[cfg (not (feature = "have_pgtk"))]
      { (*x).toolbar_is_packed = false; }
      #[cfg (feature = "have_pgtk")]
      { pgtk_output_bits! (toolbar_is_packed, x, false); }
      FRAME_TOOLBAR_TOP_HEIGHT! (f) = 0;                                 // C 6192
      FRAME_TOOLBAR_BOTTOM_HEIGHT! (f) = 0;
      FRAME_TOOLBAR_LEFT_WIDTH! (f) = 0;                                 // C 6193
      FRAME_TOOLBAR_RIGHT_WIDTH! (f) = 0;

      tbinfo = g_object_get_data (G_OBJECT! (FRAME_GTK_OUTER_WIDGET! (f)),   // C 6195
				  TB_INFO_KEY.as_ptr ())                 // C 6196
	as *mut xg_frame_tb_info;
      if ! tbinfo.is_null ()                                             // C 6197
	{
	  xfree (tbinfo as *mut c_void);                                 // C 6199
	  g_object_set_data (G_OBJECT! (FRAME_GTK_OUTER_WIDGET! (f)),    // C 6200
			     TB_INFO_KEY.as_ptr (),                      // C 6201
			     std::ptr::null_mut ());                     // C 6202
	}

      adjust_frame_size (f, -1, -1, 2, false, Qtool_bar_lines ());       // C 6205

      unblock_input ();                                                  // C 6207
    }
}

/// C 6211-6239: `void xg_change_toolbar_position (struct frame *f, Lisp_Object pos)` - move the bar:
/// nothing to do when there is none, otherwise hold a reference across the re-pack (the widget must
/// survive its removal from the box), take it out, `xg_pack_tool_bar` it at `pos`, drop the
/// reference and resize when the sizes moved.  Non-`static` (gtkutil.h 163 declares it,
/// `frame.el`-side callers reach it through `x-frame-geometry`), so `#[unsafe(no_mangle)]`.  C
/// 6217's `! top_widget` duplicates the test beside it and is carried as the same null check; C
/// 6221/6233 pass a `GtkWidget *` where the prototypes take `gpointer`, written `as gpointer`; and
/// C 6222/6224's two bits are the arm pair again.
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_change_toolbar_position (f: *mut frame, pos: Lisp_Object)   // C 6211-6239
{
  /* C 6214's `f->output_data.xp`: the `#[cfg]` pair is C 35/38's `#define xp`.  */
  #[cfg (not (feature = "have_pgtk"))]
  let x: *mut xp_output = (*f).output_data.x as *mut xp_output;         // C 6214
  #[cfg (feature = "have_pgtk")]
  let x: *mut xp_output = (*f).output_data.pgtk as *mut xp_output;      // C 6214
  let top_widget: *mut GtkWidget = (*x).toolbar_widget;                 // C 6215

  if (*x).toolbar_widget.is_null () || top_widget.is_null ()            // C 6217
    { return; }                                                         // C 6218

  block_input ();                                                       // C 6220
  g_object_ref (top_widget as gpointer);                                // C 6221
  /* C 6222's `x->toolbar_is_packed`: the bit's read (Owed 11).  */
  #[cfg (not (feature = "have_pgtk"))]
  let packed: bool = (*x).toolbar_is_packed;                            // C 6222
  #[cfg (feature = "have_pgtk")]
  let packed: bool = pgtk_output_bits! (toolbar_is_packed, x);          // C 6222
  if packed
    {
      /* C 6224's `x->toolbar_in_hbox`: the second bit.  */
      #[cfg (not (feature = "have_pgtk"))]
      let in_hbox: bool = (*x).toolbar_in_hbox;                         // C 6224
      #[cfg (feature = "have_pgtk")]
      let in_hbox: bool = pgtk_output_bits! (toolbar_in_hbox, x);       // C 6224
      if in_hbox
	{
	  gtk_container_remove (GTK_CONTAINER! ((*x).hbox_widget),      // C 6225
				top_widget);                            // C 6226
	}
      else
	{
	  gtk_container_remove (GTK_CONTAINER! ((*x).vbox_widget),      // C 6228
				top_widget);                            // C 6229
	}
    }

  xg_pack_tool_bar (f, pos);                                            // C 6232
  g_object_unref (top_widget as gpointer);                              // C 6233

  if xg_update_tool_bar_sizes (f)                                       // C 6235
    { adjust_frame_size (f, -1, -1, 2, false, Qtool_bar_lines ()); }    // C 6236

  unblock_input ();                                                     // C 6238
}

/* C 6241-6245's blanks, form feed and the "Initializing" banner, carried as C's own text.  */
/* C: /***********************************************************************
   C:                       Initializing
   C: ***********************************************************************/  */

/// C 6246-6312: `void xg_initialize (void)` - the GTK side's one-time setup, in C's order: keep
/// libXft linked (C 6252-6256), clear the three file-scope objects this file keeps (C 6258-6261),
/// clear the scroll-bar widget map under C 6263's fold, then ask GTK for the default screen's
/// settings and (before 3.16, or before GTK3 at all) set the menu-bar accelerator and the "Emacs"
/// key theme by string property, and finally make dialogs and menus close on `C-g` through two
/// binding sets.  Non-`static` (gtkutil.h 167 declares it, `xterm.c`/`pgtkterm.c` call it), so
/// `#[unsafe(no_mangle)]` with the C ABI.  **Two folds are new to this unit**: C 6282's
/// `GTK_CHECK_VERSION (3, 16, 0)` is the `gtk_check_version_ge_3_16` feature (registered by this
/// slice in `femacs/femacs-build/Cargo.toml`, whose row cites C 6282) and C 6252's `HAVE_XFT` is
/// `have_xft`; C 6305-6307's `HAVE_FREETYPE` and C 6309-6311's `HAVE_XWIDGETS` name two file-scope
/// objects the earlier slices already carry.  C 6259's `xg_ignore_gtk_scrollbar = 0;` is the port's
/// `false` (C 4351's `bool`), and C 6260-6261's four-object chain is four statements with C's own
/// line on the group.
#[cfg (feature = "use_gtk")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_initialize ()   // C 6246-6312
{
  let mut binding_set: *mut GtkBindingSet;                              // C 6249
  let settings: *mut GtkSettings;                                       // C 6250

  /* C 6252's `#if HAVE_XFT`; its `#endif` is C 6256.  */
  #[cfg (feature = "have_xft")]
  {
    /* Work around a bug with corrupted data if libXft gets unloaded.  This way
       we keep it permanently linked in.  */
    XftInit (std::ptr::null ());                                        // C 6255
  }

  gdpy_def = std::ptr::null_mut ();                                     // C 6258
  xg_ignore_gtk_scrollbar = false;                                      // C 6259
  xg_menu_cb_list.prev = std::ptr::null_mut ();                         // C 6260-6261
  xg_menu_cb_list.next = std::ptr::null_mut ();
  xg_menu_item_cb_list.prev = std::ptr::null_mut ();
  xg_menu_item_cb_list.next = std::ptr::null_mut ();

  /* C 6263's `#if defined HAVE_PGTK || !defined HAVE_GTK3`; its `#endif` is C 6266.  */
  #[cfg (any (feature = "have_pgtk", not (feature = "have_gtk3")))]
  {
    id_to_widget.max_size = 0;                                          // C 6264
    id_to_widget.used = 0;
    id_to_widget.widgets = std::ptr::null_mut ();                       // C 6265
  }

  settings = gtk_settings_get_for_screen (gdk_display_get_default_screen   // C 6268
					  (gdk_display_get_default ()));   // C 6269
  /* C 6270-6278's `#ifndef HAVE_GTK3`.  */
  #[cfg (not (feature = "have_gtk3"))]
  {
    /* Remove F10 as a menu accelerator, it does not mix well with Emacs key
       bindings.  It doesn't seem to be any way to remove properties,
       so we set it to "" which in means "no key".  */
    gtk_settings_set_string_property (settings,                         // C 6274
				      c"gtk-menu-bar-accel".as_ptr (),  // C 6275
				      c"".as_ptr (),                    // C 6276
				      EMACS_CLASS.as_ptr ());           // C 6277
  }

  /* Make GTK text input widgets use Emacs style keybindings.  This is
     Emacs after all.  */
  /* C 6282's `#if GTK_CHECK_VERSION (3, 16, 0)`; its `#else` is C 6284-6288.  */
  #[cfg (feature = "gtk_check_version_ge_3_16")]
  {
    g_object_set (settings as gpointer, c"gtk-key-theme-name".as_ptr (),   // C 6283
		  c"Emacs".as_ptr (), std::ptr::null::<c_char> ());
  }
  #[cfg (not (feature = "gtk_check_version_ge_3_16"))]
  {
    gtk_settings_set_string_property (settings,                         // C 6285
				      c"gtk-key-theme-name".as_ptr (),  // C 6286
				      c"Emacs".as_ptr (),               // C 6287
				      EMACS_CLASS.as_ptr ());           // C 6288
  }

  /* Make dialogs close on C-g.  Since file dialog inherits from
     dialog, this works for them also.  */
  binding_set = gtk_binding_set_by_class (g_type_class_ref (GTK_TYPE_DIALOG! ()));   // C 6293
  gtk_binding_entry_add_signal (binding_set, GDK_KEY_g, GDK_CONTROL_MASK,   // C 6294
				c"close".as_ptr (), 0, std::ptr::null::<c_char> ());   // C 6295

  /* Make menus close on C-g.  */
  binding_set = gtk_binding_set_by_class (g_type_class_ref              // C 6298
					  (GTK_TYPE_MENU_SHELL! ()));   // C 6299
  gtk_binding_entry_add_signal (binding_set, GDK_KEY_g, GDK_CONTROL_MASK,   // C 6300
				c"cancel".as_ptr (), 0, std::ptr::null::<c_char> ());   // C 6301
  update_theme_scrollbar_width ();                                      // C 6302
  update_theme_scrollbar_height ();                                     // C 6303

  /* C 6305-6307's `#ifdef HAVE_FREETYPE`.  */
  #[cfg (feature = "have_freetype")]
  { x_last_font_name = std::ptr::null_mut (); }                         // C 6306

  /* C 6309-6311's `#ifdef HAVE_XWIDGETS`.  */
  #[cfg (feature = "have_xwidgets")]
  { xg_gtk_initialized = true; }                                        // C 6310
}

/* C 6313's blank and C 6314's `#ifndef HAVE_PGTK`, then the five callbacks between it and
   `xg_widget_key_press_event_cb`: the two virtual-modifier translators and the three
   input-method context callbacks.  C 6314's `#endif` is C 6629 (far past this slice), so the
   four items after the first pair carry that fold as a prefix.  */

/* The nine names below are **not** in `include/gtk.rs`, although every one of them is a GDK or
   Pango row: `src/xwidget.rs` 298/306-314, `src/pgtkterm.rs` 7461-7469 and `src/pgtkim.rs` 119-219
   each declare their own copy *over* that mirror (all three units `include!` it), so putting them
   there as well would make every one of those units define the name twice (`E0428`) in any build
   that has GTK - a defect no gate in this tree currently reads, because the frozen configuration
   compiles none of them and `check-mirror-dupes.py` compares mirror rows with mirror rows.  The
   round that reconciles those three lanes' copies can move these rows into the mirror; until then
   they stand here, which is Owed 18's class.  */

/// C: gdk/gdktypes.h: `GDK_ENTER_NOTIFY` - the crossing-event type `xg_tool_bar_help_callback`'s
/// C 5415 tests.  GDK's documented ordinal (`7` is `GDK_ENTER_NOTIFY`'s neighbour `GDK_LEAVE_NOTIFY`
/// in `src/xwidget.rs`'s placeholder family, which is why this row carries `10` - the same
/// placeholder the mirror carried before this correction); **UNVERIFIED**.
#[cfg (feature = "use_gtk")]
pub const GDK_ENTER_NOTIFY: GdkEventType = 10;

/// C: gdk/gdktypes.h: `GdkModifierType`'s five remaining bits the two translators read and write
/// (`GDK_MOD1_MASK = 1 << 3`, `GDK_SUPER_MASK = 1 << 26`, `GDK_HYPER_MASK = 1 << 27`,
/// `GDK_META_MASK = 1 << 28`, `GDK_CONTROL_MASK = 1 << 2`); the values are GDK's documented ones
/// and are **UNVERIFIED**.  The gate is the two translators' own, since they are this copy's only
/// users.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_MOD1_MASK: c_uint = 1 << 3;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_SUPER_MASK: c_uint = 1 << 26;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_HYPER_MASK: c_uint = 1 << 27;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_META_MASK: c_uint = 1 << 28;
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_CONTROL_MASK: c_uint = 1 << 2;

/// C: pango/pango-attributes.h: `typedef struct _PangoAttrList PangoAttrList;` - the pointee of
/// `xg_im_context_preedit_changed`'s C 6413 `list`.  Opaque head, **UNVERIFIED**.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
#[repr(C)]
pub struct PangoAttrList
{
  _private: [u8; 0],
}
/// C: gtk/gtkimcontext.h: `void gtk_im_context_get_preedit_string (GtkIMContext *context, gchar
/// **str, PangoAttrList **attrs, gint *cursor_pos);` / C: pango/pango-attributes.h: `void
/// pango_attr_list_unref (PangoAttrList *list);` - C 6418's read and C 6434's release.
/// **UNVERIFIED**.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" {
  pub fn gtk_im_context_get_preedit_string (context: *mut GtkIMContext, str_: *mut *mut gchar,
					    attrs: *mut *mut PangoAttrList, cursor_pos: *mut gint);
  pub fn pango_attr_list_unref (list: *mut PangoAttrList);
}

/// C 6315-6336: `static void xg_add_virtual_mods (struct x_display_info *dpyinfo, GdkEventKey *key)`
/// - turn X's real modifier masks into the GDK bits the rest of this file reads: `meta_mod_mask`
/// becomes GDK's Mod1 when X has no separate alt mask and GDK's Meta when it has (C 6324), and the
/// three others map one to one.  C `static`, no address taken, so a plain `unsafe fn`; C 6318 reads
/// the state once into `modifiers` and C 6325/6327/6331/6333/6335 write `key->state` (so the read is
/// what makes "did X report this bit" independent of GDK's own additions - C's comment at C 6322-6323
/// says why).  `GDK_*_MASK` are the mirror's constants, `dpyinfo`'s four masks the X mirror's.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe fn xg_add_virtual_mods (dpyinfo: *mut x_display_info, key: *mut GdkEventKey)   // C 6315-6336
{
  let modifiers: guint = (*key).state;                                  // C 6318

  if modifiers & (*dpyinfo).meta_mod_mask != 0                           // C 6320
    {
      /* GDK always assumes Mod1 is alt, but that's no reason for
	 us to make that mistake as well.  */
      if (*dpyinfo).alt_mod_mask == 0                                   // C 6324
	{ (*key).state |= GDK_MOD1_MASK; }                              // C 6325
      else
	{ (*key).state |= GDK_META_MASK; }                              // C 6327
    }

  if modifiers & (*dpyinfo).alt_mod_mask != 0                            // C 6330
    { (*key).state |= GDK_MOD1_MASK; }                                  // C 6331
  if modifiers & (*dpyinfo).super_mod_mask != 0                          // C 6332
    { (*key).state |= GDK_SUPER_MASK; }                                 // C 6333
  if modifiers & (*dpyinfo).hyper_mod_mask != 0                          // C 6334
    { (*key).state |= GDK_HYPER_MASK; }                                 // C 6335
}

/// C 6338-6357: `static unsigned int xg_virtual_mods_to_x (struct x_display_info *dpyinfo, guint
/// virtual)` - the other direction: strip every bit GDK owns outside X's five masks (C 6341-6347's
/// `~` sum) and map Meta/Super/Hyper back through the display's own masks.  C `static`, no address
/// taken, so a plain `unsafe fn`; the return type is C's `unsigned int` (`c_uint`), and C's `~` is
/// Rust's `!` (the same bitwise complement on the same width).
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe fn xg_virtual_mods_to_x (dpyinfo: *mut x_display_info, virtual_: guint) -> c_uint   // C 6338-6357
{
  let mut modifiers: c_uint = virtual_ & !(GDK_SUPER_MASK                      // C 6341
					   | GDK_META_MASK                     // C 6342
					   | GDK_HYPER_MASK                    // C 6343
					   | GDK_MOD2_MASK                     // C 6344
					   | GDK_MOD3_MASK                     // C 6345
					   | GDK_MOD4_MASK                     // C 6346
					   | GDK_MOD5_MASK);                   // C 6347

  if virtual_ & GDK_META_MASK != 0                                      // C 6349
    { modifiers |= (*dpyinfo).meta_mod_mask; }                          // C 6350
  if virtual_ & GDK_SUPER_MASK != 0                                     // C 6351
    { modifiers |= (*dpyinfo).super_mod_mask; }                         // C 6352
  if virtual_ & GDK_HYPER_MASK != 0                                     // C 6353
    { modifiers |= (*dpyinfo).hyper_mod_mask; }                         // C 6354

  return modifiers;                                                     // C 6356
}

/// C 6359-6408: `static void xg_im_context_commit (GtkIMContext *imc, gchar *str, gpointer
/// user_data)` - the input method's `commit` handler: build a `MULTIBYTE_CHAR_KEYSTROKE_EVENT` whose
/// argument is `str` decoded as UTF-8 (C 6376-6377), falling back to a unibyte string when the
/// decoder answers nil (C 6380-6381), tag it with the `coding` property (C 6383-6385), fill in the
/// frame and - under XInput2 - the device that sent the keystroke being filtered (C 6387-6401), zero
/// the two remaining fields and store the event.  C `static` and `G_CALLBACK`'d at C 2345, so
/// `unsafe extern "C" fn`; C 6364's uninitialised `struct input_event ie` starts zeroed in the port
/// (PORTING.md 1.5 - `EVENT_INIT` takes its address), C 6375's kind store is the
/// `input_event_bits!` accessor (P-80, slice 26's finding), and C 6399's `ie.device` is a
/// `Lisp_Object` on both sides (`xi_device_t.name` too), so the assignment is direct.  C 6371-6373's
/// comment is carried at its own position, between `EVENT_INIT` and the kind store.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" fn xg_im_context_commit (imc: *mut GtkIMContext, str_: *mut gchar,
					   user_data: gpointer)   // C 6359-6408
{
  let f: *mut frame = user_data as *mut frame;                          // C 6363
  let mut ie: input_event = std::mem::zeroed ();                        // C 6364
  /* C 6365-6368's `#ifdef HAVE_XINPUT2` locals.  */
  #[cfg (feature = "have_xinput2")]
  let mut source: *mut xi_device_t;                                     // C 6366
  #[cfg (feature = "have_xinput2")]
  let mut dpyinfo: *mut x_display_info;                                 // C 6367

  EVENT_INIT ((&raw mut ie));                                           // C 6370
  /* This used to use g_utf8_to_ucs4_fast, which led to bad results
     when STR wasn't actually a UTF-8 string, which some input method
     modules commit.  */

  input_event_bits! (kind, (&raw mut ie), MULTIBYTE_CHAR_KEYSTROKE_EVENT);   // C 6375
  ie.arg = decode_string_utf_8 (Qnil (), str_, strlen (str_) as ptrdiff_t,   // C 6376
				Qnil (), false, Qnil (), Qnil ());      // C 6377

  /* STR is invalid and not really encoded in UTF-8.  */
  if NILP (ie.arg)                                                      // C 6380
    { ie.arg = build_unibyte_string (str_); }                           // C 6381

  Fput_text_property (make_fixnum (0),                                  // C 6383
		      make_fixnum (SCHARS (ie.arg) as EMACS_INT),       // C 6384
		      Qcoding (), Qt (), ie.arg);                       // C 6385

  /* C 6387-6401's `#ifdef HAVE_XINPUT2`.  */
  #[cfg (feature = "have_xinput2")]
  {
    dpyinfo = FRAME_DISPLAY_INFO! (f);                                  // C 6388

    /* There is no timestamp associated with commit events, so use the
       device that sent the last event to be filtered.  */
    if (*dpyinfo).pending_keystroke_time != 0                           // C 6392
      {
	(*dpyinfo).pending_keystroke_time = 0;                          // C 6394
	source = xi_device_from_id (dpyinfo,                            // C 6395
				    (*dpyinfo).pending_keystroke_source);   // C 6396

	if ! source.is_null ()                                          // C 6398
	  { ie.device = (*source).name; }                               // C 6399
      }
  }

  XSETFRAME! (ie.frame_or_window, f);                                   // C 6403
  ie.modifiers = 0;                                                     // C 6404
  ie.timestamp = 0;                                                     // C 6405

  kbd_buffer_store_event ((&raw mut ie) as *mut c_void);                // C 6407
}

/// C 6410-6435: `static void xg_im_context_preedit_changed (GtkIMContext *imc, gpointer user_data)`
/// - the input method's `preedit-changed` handler: ask the context for its preedit string, its
/// attribute list and the cursor's offset, build a `PREEDIT_TEXT_EVENT` from the string and, when
/// the string is not empty, tag the character under the cursor with the `cursor` property (C
/// 6425-6429's `min`/`max` pair).  C `static` and `G_CALLBACK`'d at C 2347, so `unsafe extern "C"
/// fn`; C 6413-6416's four locals are written through addresses (`str`/`list` by the getter, `inev`
/// by `EVENT_INIT`), so the port zeroes them (PORTING.md 1.5); C 6421's kind store is the accessor
/// again; and C 6425-6428's `cursor` is a `gint` inside `isize` arithmetic, spelled `cursor as
/// isize` - the `src/xfns.rs` 5144 reading of C's own twin in `x_preedit_changed_callback`.
/* C: /* This callback is called when the input method's preedit text changes.  */  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" fn xg_im_context_preedit_changed (imc: *mut GtkIMContext,
						    user_data: gpointer)   // C 6410-6435
{
  let mut list: *mut PangoAttrList = std::ptr::null_mut ();             // C 6413
  let mut str_: *mut gchar = std::ptr::null_mut ();                     // C 6414
  let mut cursor: gint = 0;                                             // C 6415
  let mut inev: input_event = std::mem::zeroed ();                      // C 6416

  gtk_im_context_get_preedit_string (imc, (&raw mut str_), (&raw mut list),   // C 6418
				     (&raw mut cursor));

  EVENT_INIT ((&raw mut inev));                                         // C 6420
  input_event_bits! (kind, (&raw mut inev), PREEDIT_TEXT_EVENT);        // C 6421
  inev.arg = build_string_from_utf8 (str_);                             // C 6422

  if SCHARS (inev.arg) != 0                                             // C 6424
    {
      Fput_text_property (make_fixnum (min (SCHARS (inev.arg) - 1,      // C 6425
					    max (0, cursor as isize))), // C 6426
			  make_fixnum (min (SCHARS (inev.arg),          // C 6427
					    max (0, cursor as isize) + 1)),   // C 6428
			  Qcursor (), Qt (), inev.arg);                 // C 6429
    }

  kbd_buffer_store_event ((&raw mut inev) as *mut c_void);              // C 6431

  g_free (str_ as gpointer);                                            // C 6433
  pango_attr_list_unref (list);                                         // C 6434
}

/// C 6437-6446: `static void xg_im_context_preedit_end (GtkIMContext *imc, gpointer user_data)` -
/// the input method's `preedit-end` handler, the shortest of the three: an empty
/// `PREEDIT_TEXT_EVENT`.  C `static` and `G_CALLBACK`'d at C 2349, so `unsafe extern "C" fn`; C
/// 6440's uninitialised `struct input_event inev` is zeroed for `EVENT_INIT`'s address (PORTING.md
/// 1.5), and C 6444's `inev.arg = Qnil;` is the port's `Qnil ()`.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" fn xg_im_context_preedit_end (imc: *mut GtkIMContext,
						user_data: gpointer)   // C 6437-6446
{
  let mut inev: input_event = std::mem::zeroed ();                      // C 6440

  EVENT_INIT ((&raw mut inev));                                         // C 6442
  input_event_bits! (kind, (&raw mut inev), PREEDIT_TEXT_EVENT);        // C 6443
  inev.arg = Qnil ();                                                   // C 6444
  kbd_buffer_store_event ((&raw mut inev) as *mut c_void);              // C 6445
}

/* C 6376's `decode_string_utf_8` is `coding.h` 695-697's declaration (the definition is
   `coding.c`'s / `src/coding.rs` 200-207's module-private block), and no mirror in this unit's graph
   has a row, so it stands at the use site under this unit's gate - Owed 18's class.  */
#[cfg (feature = "use_gtk")]
unsafe extern "C" {
  pub fn decode_string_utf_8 (arg0: Lisp_Object, text: *const c_char, nbytes: ptrdiff_t,
			      arg3: Lisp_Object, arg4: bool, arg5: Lisp_Object,
			      arg6: Lisp_Object) -> Lisp_Object;          // coding.h 695-697
}

/* C 6395's `xi_device_from_id` is `xterm.h` 2022's declaration (the definition is C 5794-5811,
   `src/xterm.rs` 6318), and no mirror in this unit's graph has a row - Owed 18's class, the
   `src/xmenu.rs` 866 shape with xterm's own two-feature gate.  */
#[cfg (all (feature = "have_x_windows", feature = "have_xinput2"))]
unsafe extern "C" {
  pub fn xi_device_from_id (dpyinfo: *mut x_display_info, id: c_int) -> *mut xi_device_t;   // xterm.h 2022
}

/* C 6448-6627's `xg_widget_key_press_event_cb`, with the four `Is…Key` macros and the keysym rows
   it reads standing above it (a `macro_rules!` is visible only in *text* order, P-92).  */

/* C 6549-6591's four `Is…Key` macros are the X11 header's, and this machine's `<X11/keysym.h>`
   carries none of them.  The bodies below are **`src/pgtkterm.rs` 7646-7662's**: the ranges C's own
   comments give at each use ("0xff50 <= x < 0xff60", "0xff80 <= x < 0xffbe", "0xffbe <= x <
   0xffe1"), measured against the X11 headers this machine has.  They are written with the numbers
   rather than with `XK_Home`/`XK_Select`/… because those rows live inside `include/xlib.rs`'s
   `x11_constants` **module**, and `include/xlib.rs` is not in this unit's graph at all (its names
   reach the units that `include!` it through `crate::x11_constants`, which this unit does not have);
   `src/xterm.rs` 31012-31044's copies name them and cite the SDK copy they were measured from.
   These four are this unit's copies (Owed 18's class).  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
macro_rules! IsCursorKey {
  ($keysym:expr) => { (0xff50 as guint) <= ($keysym) && ($keysym) < (0xff60 as guint) };
}
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
macro_rules! IsMiscFunctionKey {
  ($keysym:expr) => { (0xff60 as guint) <= ($keysym) && ($keysym) < (0xff6c as guint) };
}
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
macro_rules! IsKeypadKey {
  ($keysym:expr) => { (0xff80 as guint) <= ($keysym) && ($keysym) < (0xffbe as guint) };
}
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
macro_rules! IsFunctionKey {
  ($keysym:expr) => { (0xffbe as guint) <= ($keysym) && ($keysym) < (0xffe1 as guint) };
}

/* C 6518/6524-6593's keysym rows.  **They are not in `include/gtk.rs`**: `src/pgtkterm.rs`
   7607-7845 declares the same GDK keysyms over that mirror (it `include!`s it), so a mirror row
   would make that unit define each name twice - the "mirror-vs-unit duplicates" correction above.
   Each value is **measured** in `/opt/homebrew/include/X11/keysymdef.h` (`gdkkeysyms.h` is
   generated from that table and is not on this machine), with the header's line beside it, and the
   two ranges C's own comments give at C 6549-6551 follow from the values.  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_BackSpace: guint = 0xff08;            // keysymdef.h 200
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_Escape: guint = 0xff1b;               // keysymdef.h 208
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_Delete: guint = 0xffff;               // keysymdef.h 209
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_Shift_L: guint = 0xffe1;              // keysymdef.h 391
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_Hyper_R: guint = 0xffee;              // keysymdef.h 405
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_ISO_Left_Tab: guint = 0xfe20;         // keysymdef.h 435
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_ISO_Enter: guint = 0xfe34;            // keysymdef.h 455
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_dead_circumflex: guint = 0xfe52;      // keysymdef.h 459
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_dead_grave: guint = 0xfe50;           // keysymdef.h 457
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_dead_tilde: guint = 0xfe53;           // keysymdef.h 460
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_dead_diaeresis: guint = 0xfe57;       // keysymdef.h 465
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_dead_macron: guint = 0xfe54;          // keysymdef.h 462
/// C 6566-6568's `#ifdef GDK_KEY_dead_degree`.  **X11's table has no such keysym** (measured above:
/// `keysymdef.h` defines every other `dead_*` name C names and not this one), so the presence C's
/// `#ifdef` asks about is the one thing that cannot be measured here; `src/pgtkterm.rs` 7838-7841
/// keeps the same arm behind this feature, and the value below is a **placeholder** - the round
/// that can measure a GDK tree (`gdkkeysyms.h`) settles both.  **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk"), feature = "gdk_key_dead_degree"))]
pub const GDK_KEY_dead_degree: guint = 0xfe5d;          // placeholder, not a measured value
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_dead_acute: guint = 0xfe51;           // keysymdef.h 458
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_dead_cedilla: guint = 0xfe5b;         // keysymdef.h 469
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_dead_breve: guint = 0xfe55;           // keysymdef.h 463
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_dead_ogonek: guint = 0xfe5c;          // keysymdef.h 470
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_dead_caron: guint = 0xfe5a;           // keysymdef.h 468
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_dead_doubleacute: guint = 0xfe59;     // keysymdef.h 467
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_dead_abovedot: guint = 0xfe56;        // keysymdef.h 464

/// C: glib.h: `typedef unsigned int gunichar;` - the type of C 6600's `uc`.  **Not in
/// `include/gtk.rs`**: `src/pgtkterm.rs` 4930-4936 declares it over that mirror (the
/// "mirror-vs-unit duplicates" correction), and a mirror row for `gdk_keyval_to_unicode` below
/// could not name it either, since a mirror is textually included into units that do not define it.
/// **UNVERIFIED** (no GLib tree here).
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub type gunichar = c_uint;
/// C: gdk/gdkkeysyms-update.pl's table entry / gdk/gdk.h: `gunichar gdk_keyval_to_unicode (guint
/// keyval);` - C 6600's read, the last keysym conversion this callback needs.  It stands here with
/// `gunichar` for the reason that row gives.  **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" {
  pub fn gdk_keyval_to_unicode (keyval: guint) -> gunichar;
}

/// C 6622's `XNoOp (FRAME_X_DISPLAY (f));`.  C: Xlib.h 2856: `extern int XNoOp (Display
/// *display);` - Xlib's prototype, which `include/xlib.rs` does not carry (`src/xterm.rs` 29742
/// and 38643 are Xlib's recorded bare class there), so it stands at this use site under this
/// unit's gate - Owed 18's class.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" {
  pub fn XNoOp (display: *mut Display) -> c_int;                        // Xlib.h 2856
}

/// C 6448-6627: `static bool xg_widget_key_press_event_cb (GtkWidget *widget, GdkEvent *event,
/// gpointer user_data)` - the widget's `key-press-event` handler and the file's last big one: find
/// the frame whose widget this is (C 6463-6471's `FOR_EACH_FRAME` walk), bail out when there is
/// none or a popup is active, clear the pending-keystroke bookkeeping under XInput2, bail out again
/// unless native input is in use, build the event's frame, modifiers and timestamp (with the
/// XInput2 device when the timestamps match), and then classify the keysym: modifier, the GTK2
/// range guard, ASCII, the Unicode keysym range, the `Is…Key` family, or `gdk_keyval_to_unicode` -
/// then store it unless nothing was produced, and finally exercise the X connection.  C `static` and
/// `G_CALLBACK`'d at C 2362/2466, so `unsafe extern "C" fn`.  C 6491/6492's `EVENT_INIT` and
/// `XSETFRAME` take the union member's address in the port, C 6512's one-bit `is_modifier` is read
/// through its storage unit (P-80, the `src/pgtkterm.rs` 8030 shape), and C 6513/6519/6529/6540/6597's
/// five `goto done` are the `'done` labelled block `src/androidterm.rs` 1399-1402 establishes (C's
/// label sits at C 6615, after the last jump, and the block's body is what the label guards).
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" fn xg_widget_key_press_event_cb (widget: *mut GtkWidget, event: *mut GdkEvent,
						   user_data: gpointer) -> bool   // C 6448-6627
{
  let mut tail: Lisp_Object;                                            // C 6452
  let mut tem: Lisp_Object;
  let mut f: *mut frame = std::ptr::null_mut ();                        // C 6453
  let mut inev: buffered_input_event = std::mem::zeroed ();             // C 6454
  let keysym: guint = (*event).key.keyval;                              // C 6455
  let mut xstate: c_uint;                                               // C 6456
  let uc: gunichar;                                                     // C 6457
  /* C 6458-6461's `#ifdef HAVE_XINPUT2` locals.  */
  #[cfg (feature = "have_xinput2")]
  let mut pending_keystroke_time: Time;                                 // C 6459
  #[cfg (feature = "have_xinput2")]
  let mut source: *mut xi_device_t;                                     // C 6460

  FOR_EACH_FRAME! (tail, tem, {                                         // C 6463
    if FRAME_X_P (XFRAME (tem))                                         // C 6465
	&& FRAME_GTK_WIDGET! (XFRAME (tem)) == widget                   // C 6466
      {
	f = XFRAME (tem);                                               // C 6468
	break;                                                          // C 6469
      }
  });

  if f.is_null ()                                                       // C 6473
    { return true; }                                                    // C 6474

  if popup_activated () != 0                                            // C 6476
    { return true; }                                                    // C 6477

  /* C 6479-6485's `#ifdef HAVE_XINPUT2`.  */
  #[cfg (feature = "have_xinput2")]
  {
    pending_keystroke_time                                              // C 6480
      = (*FRAME_DISPLAY_INFO! (f)).pending_keystroke_time;              // C 6481

    if (*event).key.time as Time >= pending_keystroke_time              // C 6483
      { (*FRAME_DISPLAY_INFO! (f)).pending_keystroke_time = 0; }        // C 6484
  }

  if ! x_gtk_use_native_input                                           // C 6487
      && ! (*FRAME_DISPLAY_INFO! (f)).prefer_native_input               // C 6488
    { return true; }                                                    // C 6489

  EVENT_INIT ((&raw mut inev.ie));                                      // C 6491
  XSETFRAME! (inev.ie.frame_or_window, f);                              // C 6492

  xstate = xg_virtual_mods_to_x (FRAME_DISPLAY_INFO! (f),               // C 6494
				 (*event).key.state);                   // C 6495

  inev.ie.modifiers                                                     // C 6497
    |= x_x_to_emacs_modifiers (FRAME_DISPLAY_INFO! (f), xstate as c_int) as c_uint;   // C 6498
  inev.ie.timestamp = (*event).key.time as Time;                        // C 6499

  /* C 6501-6510's `#ifdef HAVE_XINPUT2`.  */
  #[cfg (feature = "have_xinput2")]
  {
    if (*event).key.time as Time == pending_keystroke_time              // C 6502
      {
	source = xi_device_from_id (FRAME_DISPLAY_INFO! (f),            // C 6504
				    (*FRAME_DISPLAY_INFO! (f)).pending_keystroke_source);   // C 6505

	if ! source.is_null ()                                          // C 6507
	  { inev.ie.device = (*source).name; }                          // C 6508
      }
  }

  /* C 6615's `done:` label, which every jump below reaches; it sits after the last one.  */
  'done: {
    if ((*event).key.is_modifier & 1) != 0                              // C 6512
      { break 'done; }                                                  // C 6513

    /* C 6515-6520's `#ifndef HAVE_GTK3`.  */
    #[cfg (not (feature = "have_gtk3"))]
    {
      /* FIXME: event->key.is_modifier is not accurate on GTK 2.  */

      if keysym >= GDK_KEY_Shift_L && keysym <= GDK_KEY_Hyper_R        // C 6518
	{ break 'done; }                                                // C 6519
    }

    /* First deal with keysyms which have defined
       translations to characters.  */
    if keysym >= 32 && keysym < 128                                     // C 6524
      {
	/* Avoid explicitly decoding each ASCII character.  */
	input_event_bits! (kind, (&raw mut inev.ie), ASCII_KEYSTROKE_EVENT);   // C 6527
	inev.ie.code = keysym;                                          // C 6528
	break 'done;                                                    // C 6529
      }

    /* Keysyms directly mapped to Unicode characters.  */
    if keysym >= 0x01000000 && keysym <= 0x0110FFFF                     // C 6533
      {
	input_event_bits! (kind, (&raw mut inev.ie),                     // C 6535
			   if keysym < 0x01000080                           // C 6536
			     { ASCII_KEYSTROKE_EVENT }
			   else { MULTIBYTE_CHAR_KEYSTROKE_EVENT });    // C 6538
	inev.ie.code = keysym & 0xFFFFFF;                               // C 6539
	break 'done;                                                    // C 6540
      }

    /* Random non-modifier sorts of keysyms.  */
    if ((keysym >= GDK_KEY_BackSpace && keysym <= GDK_KEY_Escape)       // C 6544
	|| keysym == GDK_KEY_Delete                                     // C 6545
	/* C 6546's `#ifdef GDK_KEY_ISO_Left_Tab`: X11's table has both names (measured above).  */
	|| (keysym >= GDK_KEY_ISO_Left_Tab && keysym <= GDK_KEY_ISO_Enter)   // C 6547
	|| IsCursorKey! (keysym)                                        // C 6549
	|| IsMiscFunctionKey! (keysym)                                  // C 6550
	|| keysym == GDK_KEY_dead_circumflex                            // C 6552
	|| keysym == GDK_KEY_dead_grave                                 // C 6555
	|| keysym == GDK_KEY_dead_tilde                                 // C 6558
	|| keysym == GDK_KEY_dead_diaeresis                             // C 6561
	|| keysym == GDK_KEY_dead_macron                                // C 6564
	/* C 6566-6568's `#ifdef GDK_KEY_dead_degree`: the one name X11's table lacks.  */
	|| { #[cfg (feature = "gdk_key_dead_degree")]
	     { keysym == GDK_KEY_dead_degree }                          // C 6567
	     #[cfg (not (feature = "gdk_key_dead_degree"))]
	     { false } }
	|| keysym == GDK_KEY_dead_acute                                 // C 6570
	|| keysym == GDK_KEY_dead_cedilla                               // C 6573
	|| keysym == GDK_KEY_dead_breve                                 // C 6576
	|| keysym == GDK_KEY_dead_ogonek                                // C 6579
	|| keysym == GDK_KEY_dead_caron                                 // C 6582
	|| keysym == GDK_KEY_dead_doubleacute                           // C 6585
	|| keysym == GDK_KEY_dead_abovedot                              // C 6588
	|| IsKeypadKey! (keysym)                                        // C 6590
	|| IsFunctionKey! (keysym)                                      // C 6591
	/* Any "vendor-specific" key is ok.  */
	|| keysym & (1 << 28) != 0)                                     // C 6593
      {
	input_event_bits! (kind, (&raw mut inev.ie), NON_ASCII_KEYSTROKE_EVENT);   // C 6595
	inev.ie.code = keysym;                                          // C 6596
	break 'done;                                                    // C 6597
      }

    uc = gdk_keyval_to_unicode (keysym);                                // C 6600

    if uc != 0                                                          // C 6602
      {
	input_event_bits! (kind, (&raw mut inev.ie),                     // C 6604
			   if SINGLE_BYTE_CHAR_P (uc as intmax_t)          // C 6604
			     { ASCII_KEYSTROKE_EVENT }                   // C 6605
			   else { MULTIBYTE_CHAR_KEYSTROKE_EVENT });    // C 6606
	inev.ie.code = uc;                                              // C 6607
      }
    else
      {
	input_event_bits! (kind, (&raw mut inev.ie), NON_ASCII_KEYSTROKE_EVENT);   // C 6611
	inev.ie.code = keysym;                                          // C 6612
      }
  }

  /* C 6615's `done:`.  */
  if input_event_bits! (kind, (&raw mut inev.ie)) != NO_EVENT           // C 6616
    {
      input_event_bits! (kind, (&raw mut xg_pending_quit_event), NO_EVENT);   // C 6618
      kbd_buffer_store_buffered_event ((&raw mut inev), (&raw mut xg_pending_quit_event));   // C 6619
    }

  XNoOp (FRAME_X_DISPLAY! (f));                                         // C 6622
  /* C 6623-6625's `#ifdef USABLE_SIGIO` - live on the frozen target (`USABLE_SIGIO 1`), so the
     port's `no_usable_sigio` feature is the arm selector (`src/sound.rs` 719-721's shape).  */
  #[cfg (not (feature = "no_usable_sigio"))]
  { raise (SIGIO); }                                                    // C 6624
  return true;                                                          // C 6626
}

/* The names below are **this unit's copies**, for the reasons the "mirror-vs-unit duplicates"
   correction records and one more: `src/xwidget.rs` 263/328/331, `src/pgtkterm.rs` 4932/6552 and
   `src/pgtkim.rs` 245 declare the GTK ones over the mirror, and the two Xlib event-type constants
   are declared per unit by `src/xfns.rs` 13205/5802, `src/xmenu.rs` 450/577 and `src/xterm.rs` 953
   (Owed 18's class).  */

/// C: X11/X.h 181: `#define KeyPress 2` - C 6632/6634's test (the same constant `src/xfns.rs`
/// 13205 carries).  **UNVERIFIED** in the sense every Xlib value is here: the number is the
/// header's own and is quoted from it.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const KeyPress: c_int = 2;                  // X.h 181
/// C: X11/extensions/XInput2.h 192: `#define XI_KeyPress 2` - C 6635's test (`src/xterm.rs` 953's
/// twin).  **UNVERIFIED** the same way.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const XI_KeyPress: c_int = 2;               // XI2.h 192

/// C: gdk/gdktypes.h: `typedef enum { … } GdkModifierType;` - the type of C 6640's `consumed`
/// (`src/pgtkterm.rs` 4932 and `src/xwidget.rs` 263 declare it over the mirror).  The width is
/// `c_int`; the enumerators this file names are its own rows above.  **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub type GdkModifierType = c_int;

/// C: X11/Xlib.h: `typedef struct { int type; unsigned long serial; Bool send_event; Display
/// *display; Window window, root, subwindow; Time time; int x, y, x_root, y_root; unsigned int
/// state; unsigned int keycode; Bool same_screen; } XKeyEvent;` - the record C 6676-6691 reads
/// through `xkey->xkey`.  `include/xlib.rs` 1556's `XEvent` stand-in carries no members, so the
/// shape stands here beside slice 14's `XButtonEvent` copy (whose measured offsets 32/64/68/88 and
/// 96-byte size this record shares, its member list differing only in the two at 80/84 - `state`
/// and `keycode` instead of `state` and `button`), and the four members C reads carry assertions.
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct XKeyEvent
{
  pub r#type: c_int,               // Xlib.h: `int type;`
  pub serial: c_ulong,             // Xlib.h: `unsigned long serial;`
  pub send_event: Bool,            // Xlib.h: `Bool send_event;`
  pub display: *mut Display,       // Xlib.h: `Display *display;`
  pub window: Window,              // Xlib.h: `Window window, root, subwindow;`
  pub root: Window,
  pub subwindow: Window,
  pub time: Time,                  // Xlib.h: `Time time;` (C 6691)
  pub x: c_int,                    // Xlib.h: `int x, y, x_root, y_root;`
  pub y: c_int,
  pub x_root: c_int,
  pub y_root: c_int,
  pub state: c_uint,               // Xlib.h: `unsigned int state;` (C 6682/6685)
  pub keycode: c_uint,             // Xlib.h: `unsigned int keycode;` (C 6676/6684)
  pub same_screen: Bool,           // Xlib.h: `Bool same_screen;`
}
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::size_of::<XKeyEvent> () == 96);
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::offset_of! (XKeyEvent, time) == 56);
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::offset_of! (XKeyEvent, state) == 80);
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
const _: () = core::assert! (core::mem::offset_of! (XKeyEvent, keycode) == 84);

/// C: gdk/gdkevents.h: `GdkEvent *gdk_event_new (GdkEventType type);` / `void gdk_event_free
/// (GdkEvent *event);` - C 6632's constructor and C 6724's release (`src/xwidget.rs` 328/331's
/// rows).  **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" {
  pub fn gdk_event_new (r#type: GdkEventType) -> *mut GdkEvent;
  pub fn gdk_event_free (event: *mut GdkEvent);
}
/// C: gtk/gtkimcontext.h: `gboolean gtk_im_context_filter_keypress (GtkIMContext *context,
/// GdkEventKey *event);` - C 6721-6722's call (`src/pgtkim.rs` 245's row).  **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
unsafe extern "C" {
  pub fn gtk_im_context_filter_keypress (context: *mut GtkIMContext, event: *mut GdkEventKey)
    -> gboolean;
}
/// C: gdk/gdkevents.h: `void gdk_event_set_device (GdkEvent *event, GdkDevice *device);` -
/// C 6650/6664's calls, which stand in the two device arms C 6647/6652 open (`src/xwidget.rs`
/// 334's row).  **UNVERIFIED.**
/* The gate is the **union** of the two arms that call it (C 6647's 3.20 and C 6652's 3.16): the
   arm sets this lane reads turn each version feature on *alone*, and GDK has had this entry point
   since 3.0, so the union is what makes both arms resolve.  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk"),
	   any (feature = "gtk_check_version_ge_3_16",
		feature = "gtk_check_version_ge_3_20")))]
unsafe extern "C" {
  pub fn gdk_event_set_device (event: *mut GdkEvent, device: *mut GdkDevice);
}
/// C: gdk/gdkseat.h: `GdkDevice *gdk_seat_get_keyboard (GdkSeat *seat);` - C 6651's read, in the
/// C 6647 arm alone (`src/xwidget.rs` 353's row).  **UNVERIFIED.**
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk"),
	   feature = "gtk_check_version_ge_3_20"))]
unsafe extern "C" {
  pub fn gdk_seat_get_keyboard (seat: *mut GdkSeat) -> *mut GdkDevice;
}

/* C 6629-6727's `xg_filter_key` and C 6730-6751's `xg_widget_style_updated`, then the file's two
   closing `#endif`s (C 6752's closes the `#ifndef HAVE_PGTK` C 6314 opened, C 6753's the file's
   `USE_GTK`).  */

/* C 6637/6632's `GDK_KEY_PRESS`/`GDK_KEY_RELEASE` are **not in `include/gtk.rs`**: `src/xwidget.rs`
   303-304 declares both over that mirror (with the same 9/10 placeholders), so this unit keeps its
   own copies - the "mirror-vs-unit duplicates" correction's rule.  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_PRESS: GdkEventType = 9;      // placeholder, not GDK's value (GTK3's ordinal)
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
pub const GDK_KEY_RELEASE: GdkEventType = 10;   // placeholder, not GDK's value (GTK3's ordinal)

/* C 6680's `XkbGroupForCoreState` is XKB's (XKBlib.h), and **this machine's copy of that header
   (libx11 1.8.13) does not define it** (measured: `grep -n GroupForCoreState
   /opt/homebrew/include/X11/XKBlib.h` finds nothing), so its body cannot be transcribed here; the
   macro below carries the documented form (`XkbStateGroup`, the core state's group being bits
   13-14) and is **UNVERIFIED**.  C's own `#ifdef HAVE_XKB` (C 6678) is `undef` in the frozen
   configuration, so the arm is dead text in every reading this tree carries; the feature name is
   `src/xterm.rs` 5185's.  */
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk"), feature = "have_xkb"))]
macro_rules! XkbGroupForCoreState {
  ($state:expr) => { ((($state) >> 13) & 0x1f) };   // documented body; UNVERIFIED
}

/// C 6629-6727: `bool xg_filter_key (struct frame *frame, XEvent *xkey)` - hand an X key event to
/// GTK's input method: build a `GdkEvent` of the right type (C 6632-6637's condition, whose
/// `HAVE_XINPUT2` conjunct is a cfg'd block expression here so C's short-circuit survives), give it
/// the frame's Gdk window (C 6644-6645), pick a keyboard device - the seat under C 6647's
/// `GTK_CHECK_VERSION (3, 20, 0)`, the first master device under C 6652's `#elif (3, 16, 0)`, and
/// nothing before that - then fill the key event from the core event (C 6676-6695) or from an
/// XInput2 cookie (C 6698-6718), and answer whatever `gtk_im_context_filter_keypress` says after
/// freeing the event.  Non-`static` (gtkutil.h 164 declares it, `xterm.c` calls it), so
/// `#[unsafe(no_mangle)]` with the C ABI.  C 6640's uninitialised `GdkModifierType consumed` is
/// zeroed (it is written by the two translate calls through its address, PORTING.md 1.5), and the
/// two `xg_event->key.state &= ~consumed` writes are `&= ! (consumed as c_uint)` (the
/// `src/pgtkterm.rs` 7928 shape).
#[cfg (all (feature = "use_gtk", not (feature = "have_pgtk")))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xg_filter_key (frame: *mut frame, xkey: *mut XEvent) -> bool   // C 6629-6727
{
  let xg_event: *mut GdkEvent                                            // C 6632
    = gdk_event_new (if (*(xkey as *const c_int)) == KeyPress            // C 6632
		       /* C 6633-6636's `#ifdef HAVE_XINPUT2` conjunct.  */
		       || { #[cfg (feature = "have_xinput2")]
			    { (*(xkey as *const XGenericEventCookie)).r#type == GenericEvent   // C 6634
				&& (*(xkey as *const XGenericEventCookie)).evtype == XI_KeyPress }   // C 6635
			    #[cfg (not (feature = "have_xinput2"))]
			    { false } }                                          // C 6636
		     { GDK_KEY_PRESS } else { GDK_KEY_RELEASE });        // C 6637
  let dpy: *mut GdkDisplay = gtk_widget_get_display (FRAME_GTK_WIDGET! (frame));   // C 6638
  let keymap: *mut GdkKeymap = gdk_keymap_get_for_display (dpy);         // C 6639
  let mut consumed: GdkModifierType = 0;                                 // C 6640
  let dpyinfo: *mut x_display_info = FRAME_DISPLAY_INFO! (frame);        // C 6641
  let result: bool;                                                      // C 6642

  (*xg_event).any.window = gtk_widget_get_window (FRAME_GTK_WIDGET! (frame));   // C 6644
  g_object_ref ((*xg_event).any.window as gpointer);                     // C 6645

  /* C 6647's `#if GTK_CHECK_VERSION (3, 20, 0)`; C 6652's `#elif GTK_CHECK_VERSION (3, 16, 0)`
     is the pair below it, and C's `#else` is empty.  */
  #[cfg (feature = "gtk_check_version_ge_3_20")]
  {
    let seat: *mut GdkSeat = gdk_display_get_default_seat (dpy);          // C 6648

    gdk_event_set_device (xg_event,                                      // C 6650
			  gdk_seat_get_keyboard (seat));                 // C 6651
  }
  #[cfg (all (not (feature = "gtk_check_version_ge_3_20"), feature = "gtk_check_version_ge_3_16"))]
  {
    let manager: *mut GdkDeviceManager = gdk_display_get_device_manager (dpy);   // C 6653
    let devices: *mut GList
      = gdk_device_manager_list_devices (manager,                        // C 6654
					 GDK_DEVICE_TYPE_MASTER);        // C 6655
    let mut device: *mut GdkDevice;                                      // C 6656
    let mut tem: *mut GList;                                             // C 6657
    tem = devices;                                                       // C 6658 (the `for` head)
    while ! tem.is_null ()
      {
	device = GDK_DEVICE! ((*tem).data);                              // C 6660

	if gdk_device_get_source (device) == GDK_SOURCE_KEYBOARD         // C 6662
	  {
	    gdk_event_set_device (xg_event, device);                     // C 6664
	    break;                                                       // C 6665
	  }
	tem = (*tem).next;                                               // C 6658 (the `for` step)
      }

    g_list_free (devices);                                               // C 6669
  }

  /* C 6672-6719's `#ifdef HAVE_XINPUT2` pair: the core arm is C 6673's `if`, its `#else` the
     XInput2 one, so the port writes both under this unit's gate.  */
  #[cfg (feature = "have_xinput2")]
  let is_core_event: bool
    = (*(xkey as *const XGenericEventCookie)).r#type != GenericEvent;   // C 6673
  #[cfg (not (feature = "have_xinput2"))]
  let is_core_event: bool = true;                                        // C 6673 (no `#else` in C)

  if is_core_event                                                       // C 6673
    {
      (*xg_event).key.hardware_keycode = (*(xkey as *const XKeyEvent)).keycode as u16;   // C 6676

      /* C 6678-6681's `#ifdef HAVE_XKB`.  */
      #[cfg (feature = "have_xkb")]
      {
	if (*dpyinfo).supports_xkb                                       // C 6679
	  { (*xg_event).key.group = XkbGroupForCoreState! ((*(xkey as *const XKeyEvent)).state) as u8; }   // C 6680
      }
      (*xg_event).key.state = (*(xkey as *const XKeyEvent)).state;       // C 6682
      gdk_keymap_translate_keyboard_state (keymap,                       // C 6683
					   (*(xkey as *const XKeyEvent)).keycode,   // C 6684
					   (*(xkey as *const XKeyEvent)).state as GdkModifierType,   // C 6685
					   (*xg_event).key.group as gint,   // C 6686
					   (&raw mut (*xg_event).key.keyval),   // C 6687
					   std::ptr::null_mut (), std::ptr::null_mut (),   // C 6688
					   (&raw mut consumed));
      xg_add_virtual_mods (dpyinfo, (&raw mut (*xg_event).key));         // C 6689
      (*xg_event).key.state &= ! (consumed as c_uint);                   // C 6690
      (*xg_event).key.time = (*(xkey as *const XKeyEvent)).time as u32;   // C 6691
      /* C 6692's `#if GTK_CHECK_VERSION (3, 6, 0)`.  */
      #[cfg (feature = "gtk_check_version_ge_3_6")]
      {
	(*xg_event).key.is_modifier                                      // C 6693
	  = gdk_x11_keymap_key_is_modifier (keymap,                      // C 6693
					    (*xg_event).key.hardware_keycode)   // C 6694
	    as c_uint;
      }
    }
  #[cfg (feature = "have_xinput2")]
  {
    if ! is_core_event                                                   // C 6698
      {
	let xev: *mut XIDeviceEvent
	  = (*(xkey as *const XGenericEventCookie)).data as *mut XIDeviceEvent;   // C 6700

	(*xg_event).key.hardware_keycode = (*xev).detail as u16;         // C 6702
	(*xg_event).key.group = (*xev).group.effective as u8;            // C 6703
	(*xg_event).key.state = (*xev).mods.effective as c_uint;         // C 6704
	(*xg_event).key.time = (*xev).time as u32;                       // C 6705
	gdk_keymap_translate_keyboard_state (keymap,                     // C 6706
					     (*xev).detail as guint,     // C 6707
					     (*xev).mods.effective,      // C 6708
					     (*xg_event).key.group as gint,   // C 6709
					     (&raw mut (*xg_event).key.keyval),   // C 6710
					     std::ptr::null_mut (), std::ptr::null_mut (),   // C 6711
					     (&raw mut consumed));
	xg_add_virtual_mods (dpyinfo, (&raw mut (*xg_event).key));       // C 6712
	(*xg_event).key.state &= ! (consumed as c_uint);                 // C 6713
	/* C 6714's `#if GTK_CHECK_VERSION (3, 6, 0)`.  */
	#[cfg (feature = "gtk_check_version_ge_3_6")]
	{
	  (*xg_event).key.is_modifier                                    // C 6715
	    = gdk_x11_keymap_key_is_modifier (keymap,                    // C 6715
					      (*xg_event).key.hardware_keycode)   // C 6716
	      as c_uint;
	}
      }
  }

  result = gtk_im_context_filter_keypress ((*(FRAME_X_OUTPUT! (frame) as *mut xp_output)).im_context,   // C 6721
					   (&raw mut (*xg_event).key))   // C 6722
    != 0;                                                              // C 6722 (`gboolean` -> `bool`)

  gdk_event_free (xg_event);                                             // C 6724

  return result;                                                         // C 6726
}

/* C 6728's `#endif` closes the `#ifndef HAVE_PGTK` that C 6314 opened - in the port that is the
   `not (have_pgtk)` gate the five items between them carry.  */

/// C 6730-6751: `static void xg_widget_style_updated (GtkWidget *widget, gpointer user_data)` -
/// GTK's `style-updated` handler, whole body under C 6730's `GTK_CHECK_VERSION (3, 10, 0)`: when the
/// frame's background is not fully opaque, clear the "opaque region" hint - through the
/// `_NET_WM_OPAQUE_REGION` property on X (C 6739-6743), through GDK on pgtk (C 6745-6748).  C
/// `static`, `G_CALLBACK`'d at C 2158, so `unsafe extern "C" fn`; C 6734's `gpointer` is
/// `as *mut frame`, C 6739's `NULL` is `std::ptr::null_mut ()` (a `gchar *` in Xlib's prototype),
/// and C 6736's `1.0` comparison is the port's (`alpha_background` is a `double`).
#[cfg (all (feature = "use_gtk", feature = "gtk_check_version_ge_3_10"))]
unsafe extern "C" fn xg_widget_style_updated (widget: *mut GtkWidget, user_data: gpointer)   // C 6730-6751
{
  let f: *mut frame = user_data as *mut frame;                           // C 6734

  if (*f).alpha_background < 1.0                                         // C 6736
    {
      /* C 6738-6749's `#ifndef HAVE_PGTK` pair.  */
      #[cfg (not (feature = "have_pgtk"))]
      {
	XChangeProperty (FRAME_X_DISPLAY! (f),                           // C 6739
			 FRAME_X_WINDOW! (f),                            // C 6740
			 (*FRAME_DISPLAY_INFO! (f)).Xatom_net_wm_opaque_region,   // C 6741
			 XA_CARDINAL, 32, PropModeReplace,               // C 6742
			 std::ptr::null_mut (), 0);                      // C 6743
      }
      #[cfg (feature = "have_pgtk")]
      {
	if ! FRAME_GTK_OUTER_WIDGET! (f).is_null ()                      // C 6745
	    && gtk_widget_get_realized (FRAME_GTK_OUTER_WIDGET! (f)) != 0   // C 6746
	  {
	    gdk_window_set_opaque_region (gtk_widget_get_window (FRAME_GTK_OUTER_WIDGET! (f)),   // C 6747
					  std::ptr::null_mut ());        // C 6748
	  }
      }
    }
}

/* C 6752's `#endif` closes the `GTK_CHECK_VERSION (3, 10, 0)` that C 6730 opened, and C 6753's
   `#endif /* USE_GTK */` is this file's own last line - the segment the port's `use_gtk` file gate
   covers end to end.  */
