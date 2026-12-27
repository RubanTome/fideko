import { Button, Label } from "@wealthfolio/ui";
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@wealthfolio/ui/components/ui/dialog";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

const SIZE = 256;

/**
 * Crops a picture to a square and returns it as base64. Drawing it again also
 * drops everything else in the file, such as where a photo was taken.
 */
export function PhotoDialog({
  file,
  busy,
  onClose,
  onSave,
}: {
  file: File;
  busy: boolean;
  onClose: () => void;
  onSave: (base64: string) => void;
}) {
  const { t } = useTranslation();
  const canvas = useRef<HTMLCanvasElement>(null);
  const [image, setImage] = useState<ImageBitmap>();
  const [failed, setFailed] = useState(false);
  const [zoom, setZoom] = useState(1);
  const [offset, setOffset] = useState({ x: 0, y: 0 });

  useEffect(() => {
    let cancelled = false;
    createImageBitmap(file).then(
      (bitmap) => !cancelled && setImage(bitmap),
      () => !cancelled && setFailed(true),
    );
    return () => {
      cancelled = true;
    };
  }, [file]);

  const scale = image ? (SIZE / Math.min(image.width, image.height)) * zoom : 1;
  const limit = (length: number, value: number) => {
    const room = Math.max(0, (length * scale - SIZE) / 2);
    return Math.min(room, Math.max(-room, value));
  };
  const x = image ? limit(image.width, offset.x) : 0;
  const y = image ? limit(image.height, offset.y) : 0;

  useEffect(() => {
    const context = canvas.current?.getContext("2d");
    if (!context || !image) return;
    const width = image.width * scale;
    const height = image.height * scale;
    context.clearRect(0, 0, SIZE, SIZE);
    context.drawImage(image, (SIZE - width) / 2 + x, (SIZE - height) / 2 + y, width, height);
  }, [image, scale, x, y]);

  function move(dx: number, dy: number) {
    setOffset({ x: x + dx, y: y + dy });
  }

  return (
    <Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
      <DialogContent className="max-w-sm">
        <DialogHeader>
          <DialogTitle>{t("settings:account_photo_position")}</DialogTitle>
        </DialogHeader>
        {failed ? (
          <p role="alert" className="text-destructive text-sm">
            {t("settings:account_photo_error")}
          </p>
        ) : (
          <div className="space-y-4">
            <canvas
              ref={canvas}
              width={SIZE}
              height={SIZE}
              tabIndex={0}
              role="img"
              aria-label={t("settings:account_photo_position")}
              className="bg-muted mx-auto size-64 cursor-grab touch-none rounded-full active:cursor-grabbing"
              onPointerDown={(event) => event.currentTarget.setPointerCapture(event.pointerId)}
              onPointerMove={(event) => event.buttons && move(event.movementX, event.movementY)}
              onKeyDown={(event) => {
                const step = {
                  ArrowLeft: [-8, 0],
                  ArrowRight: [8, 0],
                  ArrowUp: [0, -8],
                  ArrowDown: [0, 8],
                }[event.key];
                if (!step) return;
                event.preventDefault();
                move(step[0], step[1]);
              }}
            />
            <div className="space-y-1.5">
              <Label htmlFor="photo-zoom">{t("settings:account_photo_zoom")}</Label>
              <input
                id="photo-zoom"
                type="range"
                min={1}
                max={4}
                step={0.05}
                value={zoom}
                onChange={(event) => setZoom(Number(event.target.value))}
                className="accent-primary w-full"
              />
            </div>
          </div>
        )}
        <DialogFooter>
          <Button
            disabled={!image || busy}
            onClick={() => {
              const data = canvas.current?.toDataURL("image/jpeg", 0.88).split(",")[1];
              if (data) onSave(data);
            }}
          >
            {t("settings:account_photo_use")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
