import type { ReactNode } from "react";

export type IconName =
  | "activity"
  | "bell"
  | "camera"
  | "clock"
  | "fast-forward"
  | "flask"
  | "folder"
  | "folder-plus"
  | "fullscreen"
  | "globe"
  | "grid"
  | "heart"
  | "hidden"
  | "image"
  | "info"
  | "letter"
  | "list"
  | "lock-open"
  | "more"
  | "pause"
  | "pill"
  | "play"
  | "plus"
  | "reset"
  | "rewind"
  | "search"
  | "settings"
  | "shield"
  | "skip-end"
  | "skip-start"
  | "sparkle"
  | "sort"
  | "star"
  | "text-size"
  | "trash"
  | "video"
  | "volume"
  | "volume-down"
  | "volume-off"
  | "volume-up";

export function Icon({ name }: { name: IconName }) {
  let content: ReactNode;

  switch (name) {
    case "globe":
      content = (
        <>
          <circle cx="12" cy="12" r="9" />
          <path d="M3 12h18" />
          <path d="M12 3c2.5 2.6 3.8 5.6 3.8 9s-1.3 6.4-3.8 9c-2.5-2.6-3.8-5.6-3.8-9S9.5 5.6 12 3z" />
        </>
      );
      break;
    case "heart":
      content = (
        <path d="M20.8 4.7a5.5 5.5 0 0 0-7.8 0L12 5.8l-1.1-1.1a5.5 5.5 0 0 0-7.8 7.8L12 21l8.8-8.5a5.5 5.5 0 0 0 0-7.8Z" />
      );
      break;
    case "activity":
      content = (
        <>
          <path d="M3 12h4l2.5-7 5 14 2.5-7h4" />
          <path d="M20.8 4.7a5.5 5.5 0 0 0-7.8 0L12 5.8l-1.1-1.1a5.5 5.5 0 0 0-7.8 7.8L12 21l8.8-8.5a5.5 5.5 0 0 0 0-7.8Z" />
        </>
      );
      break;
    case "folder":
      content = <path d="M3 6.5h6l2 2H21v9.5a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z" />;
      break;
    case "folder-plus":
      content = (
        <>
          <path d="M3 7h6l2 2h10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z" />
          <path d="M12 12v5M9.5 14.5h5" />
        </>
      );
      break;
    case "clock":
      content = (
        <>
          <circle cx="12" cy="12" r="9" />
          <path d="M12 7v5l3.5 2" />
        </>
      );
      break;
    case "star":
      content = (
        <path d="m12 3 2.8 5.7 6.2.9-4.5 4.4 1.1 6.2L12 17.3l-5.6 2.9 1.1-6.2L3 9.6l6.2-.9Z" />
      );
      break;
    case "hidden":
      // An eye, struck through: out of view, not gone (#71).
      content = (
        <>
          <path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z" />
          <circle cx="12" cy="12" r="3" />
          <path d="M4 4l16 16" />
        </>
      );
      break;
    case "trash":
      content = (
        <>
          <path d="M4 7h16M9 7V4h6v3M7 7l1 13h8l1-13M10 11v5M14 11v5" />
        </>
      );
      break;
    case "flask":
      content = (
        <>
          <path d="M9 3h6M10 3v6l-5 9a2 2 0 0 0 1.8 3h10.4A2 2 0 0 0 19 18l-5-9V3" />
          <path d="M7.5 15h9" />
        </>
      );
      break;
    case "letter":
      content = (
        <>
          <path d="M4 7h16v12H4Z" />
          <path d="m4 8 8 6 8-6M8 4h8" />
        </>
      );
      break;
    case "image":
      content = (
        <>
          <rect x="4" y="4" width="16" height="16" rx="2" />
          <circle cx="9" cy="9" r="1.5" />
          <path d="m5 18 5-5 3 3 2-2 4 4" />
        </>
      );
      break;
    case "pill":
      content = (
        <>
          <path d="M7.2 5.2a3 3 0 0 1 4.2 0l1.4 1.4a3 3 0 0 1 0 4.2l-2 2a3 3 0 0 1-4.2 0l-1.4-1.4a3 3 0 0 1 0-4.2Z" />
          <path d="m7 10 3-3M14 13l5 5M13 17l4-4" />
        </>
      );
      break;
    case "shield":
      content = <path d="M12 3 5 6v5c0 4.7 2.9 8 7 10 4.1-2 7-5.3 7-10V6Z" />;
      break;
    case "sparkle":
      // The AI helper (#72): a large four-point star and a small one.
      content = (
        <>
          <path d="M10 3.5 11.9 8.6 17 10.5 11.9 12.4 10 17.5 8.1 12.4 3 10.5 8.1 8.6Z" />
          <path d="M18 14.5v5M15.5 17h5" />
        </>
      );
      break;
    case "settings":
      content = (
        <>
          <path d="M9.30,5.32 10.02,2.71 13.98,2.71 14.70,5.32 16.43,6.33 19.06,5.64 21.04,9.06 19.13,11.00 19.13,13.00 21.04,14.94 19.06,18.36 16.43,17.67 14.70,18.68 13.98,21.29 10.02,21.29 9.30,18.68 7.57,17.67 4.94,18.36 2.96,14.94 4.87,13.00 4.87,11.00 2.96,9.06 4.94,5.64 7.57,6.33Z" />
          <circle cx="12" cy="12" r="3.3" />
        </>
      );
      break;
    case "plus":
      content = <path d="M12 5v14M5 12h14" />;
      break;
    case "text-size":
      content = (
        <path d="M3 19 8.5 5 14 19M5.3 14h6.4M15 19l3-7.5 3 7.5M16.2 16.2h3.6" />
      );
      break;
    case "search":
      content = (
        <>
          <circle cx="10.5" cy="10.5" r="6.5" />
          <path d="m16 16 5 5" />
        </>
      );
      break;
    case "sort":
      content = (
        <>
          <path d="M8 5v14M5 16l3 3 3-3M14 7h6M14 12h4M14 17h2" />
        </>
      );
      break;
    case "list":
      content = (
        <>
          <path d="M9 6h11M9 12h11M9 18h11" />
          <circle cx="4" cy="6" r="1" />
          <circle cx="4" cy="12" r="1" />
          <circle cx="4" cy="18" r="1" />
        </>
      );
      break;
    case "grid":
      content = (
        <>
          <rect x="4" y="4" width="6" height="6" />
          <rect x="14" y="4" width="6" height="6" />
          <rect x="4" y="14" width="6" height="6" />
          <rect x="14" y="14" width="6" height="6" />
        </>
      );
      break;
    case "more":
      content = (
        <>
          <circle cx="12" cy="5" r="1" />
          <circle cx="12" cy="12" r="1" />
          <circle cx="12" cy="19" r="1" />
        </>
      );
      break;
    case "lock-open":
      content = (
        <>
          <rect x="5" y="10" width="14" height="10" rx="2" />
          <path d="M9 10V7a4 4 0 0 1 7.5-2" />
        </>
      );
      break;
    case "camera":
      content = (
        <>
          <path d="M4 8h4l1.5-2h5L16 8h4v11H4Z" />
          <circle cx="12" cy="13" r="3" />
        </>
      );
      break;
    case "pause":
      content = (
        <>
          <path d="M9 6v12M15 6v12" />
        </>
      );
      break;
    case "play":
      content = <path d="M8 5v14l11-7Z" />;
      break;
    case "video":
      content = (
        <>
          <rect x="3" y="6" width="13" height="12" rx="2" />
          <path d="M16 10.5 21 8v8l-5-2.5" />
        </>
      );
      break;
    case "info":
      content = (
        <>
          <circle cx="12" cy="12" r="9" />
          <path d="M12 11v6M12 7h.01" />
        </>
      );
      break;
    case "bell":
      content = (
        <>
          <path d="M6 9a6 6 0 0 1 12 0c0 6 2.5 7.5 2.5 7.5h-17S6 15 6 9z" />
          <path d="M10 20a2 2 0 0 0 4 0" />
        </>
      );
      break;
    case "reset":
      content = <path d="M4 9V4l3 3a8 8 0 1 1-2 8" />;
      break;
    // The video player's buttons (#359). Each says what pressing it does.
    case "rewind":
      content = <path d="m11 6-6 6 6 6M19 6l-6 6 6 6" />;
      break;
    case "fast-forward":
      content = <path d="m13 6 6 6-6 6M5 6l6 6-6 6" />;
      break;
    case "skip-start":
      // A bar and a triangle pointing at it: to the start.
      content = <path d="M6 5v14M19 5v14l-9-7Z" />;
      break;
    case "skip-end":
      content = <path d="M18 5v14M5 5v14l9-7Z" />;
      break;
    case "volume":
      // A speaker and its sound: the sound is on.
      content = (
        <>
          <path d="M4 9.5v5h3.5l4.5 4v-13l-4.5 4Z" />
          <path d="M15.5 9.2a4 4 0 0 1 0 5.6M18 6.8a7.5 7.5 0 0 1 0 10.4" />
        </>
      );
      break;
    case "fullscreen":
      // Four corners: show the video full screen.
      content = <path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5" />;
      break;
    case "volume-off":
      // A speaker struck through: the sound is muted.
      content = (
        <>
          <path d="M4 9.5v5h3.5l4.5 4v-13l-4.5 4Z" />
          <path d="m16 9.5 5 5M21 9.5l-5 5" />
        </>
      );
      break;
    case "volume-up":
      content = (
        <>
          <path d="M4 9.5v5h3.5l4.5 4v-13l-4.5 4Z" />
          <path d="M16 12h5M18.5 9.5v5" />
        </>
      );
      break;
    case "volume-down":
      content = (
        <>
          <path d="M4 9.5v5h3.5l4.5 4v-13l-4.5 4Z" />
          <path d="M16 12h5" />
        </>
      );
      break;
  }

  return (
    <svg className="icon" viewBox="0 0 24 24" aria-hidden="true">
      {content}
    </svg>
  );
}
