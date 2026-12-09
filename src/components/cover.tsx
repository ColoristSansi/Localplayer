import { BrandCover } from "@/components/brand-cover";
import { coverSrc } from "@/lib/api";
import { cn } from "@/lib/utils";
import { useMemo, useState } from "react";

interface CoverProps {
  cover: string | null;
  name: string;
  className?: string;
}

export function Cover({ cover, name, className }: CoverProps) {
  const src = useMemo(() => coverSrc(cover), [cover]);
  const [failed, setFailed] = useState(false);

  if (!src || failed) {
    return (
      <div className={cn("overflow-hidden", className)}>
        <BrandCover name={name} className="h-full w-full" />
      </div>
    );
  }

  return (
    <img
      src={src}
      className={cn("object-contain", className)}
      onError={() => setFailed(true)}
      draggable={false}
      alt=""
    />
  );
}
