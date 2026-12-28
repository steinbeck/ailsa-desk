/** Icons drawn for this app, all on a 16-point grid with one line weight. */
const paths = {
  undo: "M3.5 6.5h6a3.5 3.5 0 0 1 0 7H7M3.5 6.5l3-3M3.5 6.5l3 3",
  redo: "M12.5 6.5h-6a3.5 3.5 0 0 0 0 7H9M12.5 6.5l-3-3M12.5 6.5l-3 3",
  add: "M8 3.5v9M3.5 8h9",
  help: "M5.6 6.2a2.4 2.4 0 1 1 3.6 2.1c-.8.5-1.2.9-1.2 1.7M8 12.4h.01",
  up: "M4 10l4-4 4 4",
  down: "M4 6l4 4 4-4",
  close: "M4.5 4.5l7 7M11.5 4.5l-7 7",
  columnLeft: "M2.5 3.5h11v9h-11zM6.5 3.5v9M4 6h1M4 8h1",
  columnRight: "M2.5 3.5h11v9h-11zM9.5 3.5v9M11 6h1M11 8h1",
  check: "M3.5 8.5l3 3 6-7",
  more: "M3.6 8h.01M8 8h.01M12.4 8h.01",
} as const;

export function Icon({ name }: { name: keyof typeof paths }) {
  return (
    <svg className="icon" viewBox="0 0 16 16" aria-hidden="true">
      <path d={paths[name]} />
    </svg>
  );
}
