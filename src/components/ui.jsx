import { useState } from "react";

// I pezzi con cui sono fatte tutte le viste. Pochi e sempre uguali: una riga e
// un'etichetta a sinistra del filo e un controllo a destra, ovunque.

export function Group({ title, note, children }) {
  return (
    <section className="tv-group">
      {title ? <h2 className="tv-group-title">{title}</h2> : null}
      {note ? <p className="tv-group-note">{note}</p> : null}
      {children}
    </section>
  );
}

export function Row({ label, hint, htmlFor, children }) {
  const Label = htmlFor ? "label" : "div";

  return (
    <div className="tv-row">
      <Label className="tv-row-label" htmlFor={htmlFor}>
        {label}
        {hint ? <span className="tv-row-hint">{hint}</span> : null}
      </Label>
      <div className="tv-row-body">{children}</div>
    </div>
  );
}

export function Switch({ checked, onChange, label, disabled = false }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      className="tv-switch"
      onClick={() => onChange(!checked)}
    />
  );
}

/// Un campo per una chiave: nascosto finche non si chiede di vederlo, con
/// accanto la prova che la chiave funzioni davvero.
export function SecretField({ id, value, onChange, placeholder, labels, onTest }) {
  const [visible, setVisible] = useState(false);
  const [result, setResult] = useState({ tone: "", message: "" });
  const [busy, setBusy] = useState(false);

  const test = async () => {
    if (!value.trim()) {
      setResult({ tone: "error", message: labels.empty });
      return;
    }

    setBusy(true);
    setResult({ tone: "", message: labels.testing });

    try {
      await onTest(value.trim());
      setResult({ tone: "ok", message: labels.ok });
    } catch (error) {
      setResult({ tone: "error", message: error?.message || labels.failed });
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <div className="tv-inline">
        <input
          id={id}
          className="tv-field"
          data-mono="true"
          type={visible ? "text" : "password"}
          value={value}
          placeholder={placeholder}
          autoComplete="off"
          spellCheck={false}
          onChange={(event) => {
            onChange(event.target.value);
            setResult({ tone: "", message: "" });
          }}
        />
        <button
          type="button"
          className="tv-btn"
          aria-pressed={visible}
          onClick={() => setVisible((current) => !current)}
        >
          {visible ? labels.hide : labels.show}
        </button>
        <button type="button" className="tv-btn" disabled={busy} onClick={test}>
          {labels.test}
        </button>
      </div>
      {result.message ? (
        <p className="tv-note" data-tone={result.tone} role="status">
          {result.message}
        </p>
      ) : null}
    </>
  );
}
