import { useRef, useState } from "react";
import { SUPPORT_COPY } from "./copy";
import { encodeImage, readDataUrl, type Encoded } from "./images";
import { IMAGE_MIMES, MAX_IMAGES, NO_CROP, setCrop, type Crop, type ImageMime } from "./ticketModel";

export type Attachment = {
  id: string;
  source: string;
  mime: ImageMime;
  crop: Crop;
  /** What would be sent. `null` while it is being made or when the image was refused. */
  out: Encoded | null;
  busy: boolean;
};

/** The chosen images. Only the user adds one: a file or Ctrl+V; the app takes no screenshot. */
export function useAttachments() {
  const [items, setItems] = useState<Attachment[]>([]);
  const [rejected, setRejected] = useState<"type" | "count" | null>(null);
  const count = useRef(0);
  const latest = useRef(new Map<string, number>());

  const encode = async (id: string, source: string, mime: ImageMime, crop: Crop) => {
    const turn = (latest.current.get(id) ?? 0) + 1;
    latest.current.set(id, turn);
    setItems((all) => all.map((item) => (item.id === id ? { ...item, crop, out: null, busy: true } : item)));
    const out = await encodeImage(source, mime, crop);
    if (latest.current.get(id) !== turn) return;
    setItems((all) => all.map((item) => (item.id === id ? { ...item, out, busy: false } : item)));
  };

  const add = async (files: readonly File[]) => {
    setRejected(null);
    for (const file of files) {
      const mime = IMAGE_MIMES.find((known) => known === file.type);
      if (mime === undefined) {
        setRejected("type");
        continue;
      }
      if (count.current >= MAX_IMAGES) {
        setRejected("count");
        return;
      }
      count.current += 1;
      try {
        const source = await readDataUrl(file);
        const id = crypto.randomUUID();
        setItems((all) => [...all, { id, source, mime, crop: NO_CROP, out: null, busy: true }]);
        await encode(id, source, mime, NO_CROP);
      } catch {
        count.current -= 1;
        setRejected("type");
      }
    }
  };

  return {
    items,
    rejected,
    add,
    remove: (id: string) => {
      count.current -= 1;
      setRejected(null);
      setItems((all) => all.filter((item) => item.id !== id));
    },
    trim: (item: Attachment, side: keyof Crop, percent: number) => {
      void encode(item.id, item.source, item.mime, setCrop(item.crop, side, percent));
    },
    clear: () => {
      count.current = 0;
      setRejected(null);
      setItems([]);
    },
    ready: items.every((item) => item.out !== null),
  };
}

export function ImagePicker({ locale, attachments }: { locale: "th" | "en"; attachments: ReturnType<typeof useAttachments> }) {
  const text = SUPPORT_COPY[locale].tickets;
  return (
    <fieldset className="support-images">
      <legend>{text.images}</legend>
      <p className="support-note">{text.imagesOnly}</p>
      <p className="support-note">{text.imagesCheck}</p>
      <input type="file" accept={IMAGE_MIMES.join(",")} multiple aria-label={text.addImage}
        disabled={attachments.items.length >= MAX_IMAGES}
        onChange={(event) => {
          void attachments.add(Array.from(event.currentTarget.files ?? []));
          event.currentTarget.value = "";
        }} />
      <p className="support-note">{text.paste}</p>
      {attachments.rejected && <p className="support-warning" role="alert">{attachments.rejected === "type" ? text.imageType : text.imageCount}</p>}
      {attachments.items.map((item, index) => (
        <figure key={item.id} className="support-image">
          {item.out && <img src={item.out.dataUrl} alt={`${text.image} ${index + 1}`} />}
          <figcaption>
            {text.image} {index + 1}: {item.out ? `${item.out.width}×${item.out.height}, ${Math.ceil(item.out.bytes / 1024)} KB` : item.busy ? text.imageBusy : text.imageTooLarge}
          </figcaption>
          <div className="support-crop">
            {(["left", "top", "right", "bottom"] as const).map((side) => (
              <label key={side}>{text.crop[side]} {item.crop[side]}%
                <input type="range" min={0} max={95} value={item.crop[side]}
                  onChange={(event) => attachments.trim(item, side, Number(event.currentTarget.value))} />
              </label>
            ))}
          </div>
          <button type="button" onClick={() => attachments.remove(item.id)}>{text.removeImage} {index + 1}</button>
        </figure>
      ))}
    </fieldset>
  );
}
