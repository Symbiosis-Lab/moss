// Dump every representation of a file's Finder icon as <outdir>/<pixels>.png.
//
// Usage: osascript -l JavaScript dump-icon-reps.js <outdir> <path>
//
// gen-app-icons.sh needs the live app-icon plate rather than a redrawn
// approximation: its continuous corner is not something a roundrectangle
// reproduces.
ObjC.import('AppKit');
var args = $.NSProcessInfo.processInfo.arguments;
var outdir = ObjC.unwrap(args.objectAtIndex(4));
var target = ObjC.unwrap(args.objectAtIndex(5));
var reps = $.NSWorkspace.sharedWorkspace.iconForFile(target).representations;
for (var i = 0; i < reps.count; i++) {
  var rep = reps.objectAtIndex(i);
  var w = Number(rep.pixelsWide);
  var img = $.NSImage.alloc.initWithSize($.NSMakeSize(w, w));
  img.addRepresentation(rep);
  var bmp = $.NSBitmapImageRep.imageRepWithData(img.TIFFRepresentation);
  var png = bmp.representationUsingTypeProperties($.NSBitmapImageFileTypePNG, $());
  png.writeToFileAtomically($.NSString.stringWithString(outdir + "/" + w + ".png"), true);
}
