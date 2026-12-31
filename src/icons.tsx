/** Line icons on a 20 px grid, drawn for this app in the proportions of the system's symbols. */
const paths = {
  search: <><circle cx="8.8" cy="8.8" r="5.3" /><path d="m12.8 12.8 4 4" /></>,
  menu: <path d="M3.5 5.5h13M3.5 10h13M3.5 14.5h8" />,
  back: <path d="m12 4.8-5.2 5.2 5.2 5.2" />,
  forward: <path d="m8 4.8 5.2 5.2L8 15.2" />,
  sidebar: <><rect x="2.8" y="4" width="14.4" height="12" rx="2.4" /><path d="M7.8 4v12" /></>,
  plus: <path d="M10 4v12M4 10h12" />,
  gear: <><path d="M8.5 4.5L8.7 2.5L11.3 2.5L11.5 4.5L12.9 5.1L14.4 3.8L16.2 5.6L14.9 7.1L15.5 8.5L17.5 8.7L17.5 11.3L15.5 11.5L14.9 12.9L16.2 14.4L14.4 16.2L12.9 14.9L11.5 15.5L11.3 17.5L8.7 17.5L8.5 15.5L7.1 14.9L5.6 16.2L3.8 14.4L5.1 12.9L4.5 11.5L2.5 11.3L2.5 8.7L4.5 8.5L5.1 7.1L3.8 5.6L5.6 3.8L7.1 5.1z" /><circle cx="10" cy="10" r="2.3" /></>,
  waves: <path d="M3 8.5v3M6.5 5.5v9M10 3v14M13.5 6.5v7M17 8.5v3" />,
  tray: <><path d="M3 11.5 5 4.6h10l2 6.9V15a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z" /><path d="M3 11.5h4l1 2h4l1-2h4" /></>,
  people: <><circle cx="7.4" cy="7" r="2.8" /><path d="M2.2 16c.3-3 2.4-4.6 5.2-4.6s4.9 1.6 5.2 4.6z" /><path d="M12.6 4.6a2.6 2.6 0 1 1 .6 5M14.6 12c1.8.5 3 1.8 3.2 4h-2.6" /></>,
  translate: <><path d="M2.6 5h8M6.6 3.2V5M4 11.4c2.8-1 4.6-3.2 5-6.4M4.4 7.6c.8 1.8 2.4 3.2 4.6 3.8" /><path d="m10.2 17 3.4-8.4L17 17M11.4 14.2h4.4" /></>,
  mic: <><rect x="7.4" y="2.6" width="5.2" height="9" rx="2.6" /><path d="M4.6 9.6a5.4 5.4 0 0 0 10.8 0M10 15v2.6" /></>,
  computer: <><rect x="2.6" y="3.6" width="14.8" height="10" rx="1.8" /><path d="M7 16.6h6M10 13.8v2.6" /></>,
  app: <><rect x="3" y="3.6" width="14" height="12.8" rx="2.4" /><path d="M3 7.4h14M5.6 5.5h.01M7.8 5.5h.01" /></>,
  minus: <path d="M4.5 10h11" />,
  close: <path d="m5 5 10 10M15 5 5 15" />,
  chevrons: <path d="m6.8 7.6 3.2-3.4 3.2 3.4M6.8 12.4l3.2 3.4 3.2-3.4" />,
  chevron: <path d="m5.4 7.8 4.6 4.6 4.6-4.6" />,
  check: <path d="m4.2 10.6 3.8 3.8 7.8-8.6" />,
  share: <><path d="M10 12V2.8M6.8 5.8 10 2.6l3.2 3.2" /><path d="M6.4 8.6H5.2A1.2 1.2 0 0 0 4 9.8v6A1.2 1.2 0 0 0 5.2 17h9.6a1.2 1.2 0 0 0 1.2-1.2v-6a1.2 1.2 0 0 0-1.2-1.2h-1.2" /></>,
  up: <path d="M10 16V4.5M5.5 9 10 4.5 14.5 9" />,
  sun: <><circle cx="10" cy="10" r="3.2" /><path d="M10 2.6v1.8M10 15.6v1.8M2.6 10h1.8M15.6 10h1.8M4.8 4.8 6 6M14 14l1.2 1.200M15.2 4.8 14 6M6 14l-1.2 1.2" /></>,
  moon: <path d="M16.4 11.8A6.8 6.8 0 0 1 8.2 3.6a6.8 6.8 0 1 0 8.2 8.200z" />,
  auto: <><circle cx="10" cy="10" r="6.8" /><path d="M10 3.200a6.8 6.8 0 0 1 0 13.600z" fill="currentColor" stroke="none" /></>,
  globe: <><circle cx="10" cy="10" r="7" /><path d="M3 10h14M10 3c2.2 2 3.2 4.3 3.2 7s-1 5-3.2 7c-2.2-2-3.2-4.3-3.2-7s1-5 3.2-7z" /></>,
  text: <path d="m2.6 15 3.9-10 3.9 10M4 11.600h5M17 9.400V15M17 12.200a2.5 2.8 0 1 1-5 0 2.5 2.8 0 0 1 5 0z" />,
  help: <><circle cx="10" cy="10" r="7" /><path d="M7.9 8.100a2.1 2.1 0 1 1 3.1 1.900c-.7.4-1 .8-1 1.500M10 13.800v.1" /></>,
  import: <><path d="M10 2.6v9.4M6.8 8.8 10 12l3.2-3.2" /><path d="M6.4 7.6H5.2A1.2 1.2 0 0 0 4 8.8v7A1.2 1.2 0 0 0 5.2 17h9.6a1.2 1.2 0 0 0 1.2-1.2v-7a1.2 1.2 0 0 0-1.2-1.2h-1.2" /></>,
  download: <><circle cx="10" cy="10" r="7.2" /><path d="M10 6.2v7M7.2 10.6 10 13.4l2.8-2.8" /></>,
  external: <path d="M6.4 13.6 13.8 6.2M7.6 5.8h6.6v6.6" />,
  more: <><circle cx="4.6" cy="10" r=".9" fill="currentColor" /><circle cx="10" cy="10" r=".9" fill="currentColor" /><circle cx="15.4" cy="10" r=".9" fill="currentColor" /></>,
  pencil: <path d="m4 16 .7-3.4 8.6-8.6a1.5 1.5 0 0 1 2.1 0l.6.6a1.5 1.5 0 0 1 0 2.1L7.4 15.3z" />,
  copy: <><rect x="7" y="7" width="9.6" height="9.6" rx="2" /><path d="M13 4.6A1.6 1.6 0 0 0 11.4 3.4H5A1.6 1.6 0 0 0 3.4 5v6.4A1.6 1.6 0 0 0 4.6 13" /></>,
  folder: <path d="M2.8 5.6A1.4 1.4 0 0 1 4.2 4.2h3.4l1.6 1.8h6.6a1.4 1.4 0 0 1 1.4 1.4v7a1.4 1.4 0 0 1-1.4 1.4H4.2a1.4 1.4 0 0 1-1.4-1.4z" />,
  trash: <path d="M3.6 5.4h12.8M7.6 5.2V3.6h4.8v1.6M5 5.4l.8 10.4a1.3 1.3 0 0 0 1.3 1.2h5.8a1.3 1.3 0 0 0 1.3-1.2L15 5.4M8.4 8.4l.2 5.4M11.6 8.4l-.2 5.4" />,
  doc: <><path d="M5 3h6.6L15 6.4V16a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1z" /><path d="M7.4 9.4h5.2M7.4 12.4h5.2" /></>,
  refresh: <path d="M15.8 8A6.2 6.2 0 1 0 16 11.6M16.2 4v4.2H12" />,
  chip: <><rect x="5" y="5" width="10" height="10" rx="2" /><path d="M8 2.8V5M12 2.8V5M8 15v2.2M12 15v2.2M2.8 8H5M2.8 12H5M15 8h2.2M15 12h2.2" /></>,
  warning: <><path d="M10 3.4 17.4 16H2.6z" /><path d="M10 8.2v3.6M10 13.9v.01" /></>,
};

export type IconName = keyof typeof paths;

export function Icon({ name, size = 18 }: { name: IconName; size?: number }) {
  return (
    <svg className="icon" width={size} height={size} viewBox="0 0 20 20" aria-hidden="true">
      {paths[name]}
    </svg>
  );
}

export const PlayIcon = () => (
  <svg width="22" height="22" viewBox="0 0 22 22" aria-hidden="true">
    <path d="M6.5 4.1c0-.9 1-1.5 1.8-1l10.2 6.7c.8.5.8 1.8 0 2.3L8.3 18.900c-.8.5-1.8-.1-1.8-1z" fill="currentColor" />
  </svg>
);

export const PauseIcon = ({ size = 22 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 22 22" aria-hidden="true">
    <rect x="5" y="3.6" width="4.3" height="14.8" rx="1.3" fill="currentColor" />
    <rect x="12.7" y="3.6" width="4.3" height="14.8" rx="1.3" fill="currentColor" />
  </svg>
);

export const Skip = ({ back }: { back?: boolean }) => (
  <svg className="icon" width="22" height="22" viewBox="0 0 22 22" aria-hidden="true">
    <g transform={back ? undefined : "matrix(-1 0 0 1 22 0)"}>
      <path d="M5.3 6.600A7.8 7.8 0 1 1 3.3 12M5 2.800v4.100h4.1" />
    </g>
    <text x="11.2" y="14.6" textAnchor="middle" fontSize="7" fontWeight="700" fill="currentColor" stroke="none">
      15
    </text>
  </svg>
);
