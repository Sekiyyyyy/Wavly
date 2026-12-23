interface SegmentedProps<T> {
  /** Names the choice for assistive tech. */
  label: string;
  value: T;
  options: readonly { value: T; label: string }[];
  onChange: (value: T) => void;
}

/** A few choices next to each other, the chosen one under a piece of glass. */
export function Segmented<T extends string | number>({ label, value, options, onChange }: SegmentedProps<T>) {
  return (
    <span role="radiogroup" aria-label={label} className="flex h-[34px] w-[min(280px,100%)] flex-none rounded-pill bg-black/20 p-[3px]">
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          aria-checked={option.value === value}
          onClick={() => onChange(option.value)}
          className="min-w-0 flex-1 cursor-pointer truncate rounded-pill px-1.5 type-callout-medium text-secondary transition-[background-color,color,box-shadow] duration-150 hover:text-primary aria-checked:bg-quaternary aria-checked:text-primary aria-checked:[box-shadow:var(--field-edge)]"
        >
          {option.label}
        </button>
      ))}
    </span>
  );
}
