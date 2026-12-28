type Box = Record<string, unknown>;
export type AttachmentScan = {
  uid: string;
  seq: string;
  ids: string[];
  records: [string, string, Box][];
};

/** Use every sealed body, including historical versions and nested trash.
 * Match raw ids too: file records don't use the Markdown att: prefix. */
export async function unusedAttachments(
  scan: AttachmentScan,
  open: (coll: string, id: string, sealed: Box) => Promise<Box>,
  local: unknown[],
) {
  const unused = new Set(scan.ids.filter((id) => /^[0-9a-f]{24}$/.test(id)));
  function protect(value: unknown) {
    for (const match of JSON.stringify(value).matchAll(/[0-9a-f]{24}/gi)) unused.delete(match[0].toLowerCase());
  }
  for (const doc of local) protect(doc);
  for (const [coll, id, sealed] of scan.records) {
    const payload = await open(coll, id, sealed);
    if (payload.deleted !== true && (payload.deleted !== false || !payload.document ||
        typeof payload.document !== 'object' || Array.isArray(payload.document))) throw new Error('Invalid record');
    protect(payload);
  }
  return [...unused].slice(0, 2000);
}
