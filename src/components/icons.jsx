// Le icone della finestra: disegnate qui, tutte con lo stesso tratto.
//
// Sedici punti, linea da un punto e mezzo, estremi arrotondati. Non vengono
// da una libreria perche ne servono una dozzina, e una libreria ne porterebbe
// un migliaio con un tratto scelto da qualcun altro.

function Icon({ children, size = 16, ...rest }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
      {...rest}
    >
      {children}
    </svg>
  );
}

export function IconRoll(props) {
  return (
    <Icon {...props}>
      <path d="M4 1.75h8v12.5l-1.33-1-1.34 1-1.33-1-1.33 1-1.34-1-1.33 1z" />
      <path d="M6.25 5h3.5M6.25 7.75h3.5" />
    </Icon>
  );
}

export function IconWords(props) {
  return (
    <Icon {...props}>
      <path d="M2.5 12.5 6 3.5h.5L10 12.5M3.9 9.5h4.7" />
      <path d="M13.25 3.5v9" />
    </Icon>
  );
}

export function IconEngine(props) {
  return (
    <Icon {...props}>
      <path d="M2 8h.5M4.75 5.5v5M7.5 3v10M10.25 5.5v5M13 7v2" />
    </Icon>
  );
}

export function IconGeneral(props) {
  return (
    <Icon {...props}>
      <path d="M2.5 5h5M11.5 5h2M2.5 11h2M8.5 11h5" />
      <circle cx="9.5" cy="5" r="1.75" />
      <circle cx="6.5" cy="11" r="1.75" />
    </Icon>
  );
}

export function IconStats(props) {
  return (
    <Icon {...props}>
      <path d="M2 13.5h12M4 11V8M8 11V3.5M12 11V6" />
    </Icon>
  );
}

export function IconSearch(props) {
  return (
    <Icon {...props}>
      <circle cx="7" cy="7" r="4.25" />
      <path d="m10.25 10.25 3.25 3.25" />
    </Icon>
  );
}

export function IconCopy(props) {
  return (
    <Icon {...props}>
      <rect x="5.5" y="5.5" width="8" height="8" rx="1.5" />
      <path d="M3.5 10.5H3a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1h6.5a1 1 0 0 1 1 1v.5" />
    </Icon>
  );
}

export function IconStar({ filled = false, ...props }) {
  return (
    <Icon {...props} fill={filled ? "currentColor" : "none"}>
      <path d="m8 2.2 1.76 3.57 3.94.57-2.85 2.78.67 3.92L8 11.19l-3.52 1.85.67-3.92L2.3 6.34l3.94-.57z" />
    </Icon>
  );
}

export function IconTrash(props) {
  return (
    <Icon {...props}>
      <path d="M3 4.5h10M6.5 4.5V3a.5.5 0 0 1 .5-.5h2a.5.5 0 0 1 .5.5v1.5M4.5 4.5l.5 8a1 1 0 0 0 1 1h4a1 1 0 0 0 1-1l.5-8M7 7.25v3.5M9 7.25v3.5" />
    </Icon>
  );
}

export function IconExternal(props) {
  return (
    <Icon {...props}>
      <path d="M9.5 2.5h4v4M13.5 2.5 8 8M11.5 9.5V12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5.5a1 1 0 0 1 1-1h2.5" />
    </Icon>
  );
}
