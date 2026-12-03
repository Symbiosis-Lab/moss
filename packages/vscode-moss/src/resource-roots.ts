import path from 'node:path';

export function documentResourceRoots(documentPath: string, workspacePath: string | undefined, mediaPath: string): string[] {
  const documentDirectory = path.dirname(documentPath);
  const roots = [mediaPath];
  if (workspacePath && isWithin(workspacePath, documentPath)) roots.unshift(workspacePath);
  else roots.unshift(documentDirectory);
  return roots;
}

function isWithin(root: string, target: string): boolean {
  const relative = path.relative(path.resolve(root), path.resolve(target));
  return relative === '' || (!relative.startsWith(`..${path.sep}`) && relative !== '..' && !path.isAbsolute(relative));
}
