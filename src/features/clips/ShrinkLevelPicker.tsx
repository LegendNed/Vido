import { Segmented } from "../../components/controls";
import { SHRINK_LEVELS, type ShrinkLevel } from "./shrink";

/** The shrink level choice with a line about what it does. */
export function ShrinkLevelPicker({
  value,
  onChange,
}: {
  value: ShrinkLevel;
  onChange: (level: ShrinkLevel) => void;
}) {
  return (
    <>
      <Segmented<ShrinkLevel>
        value={value}
        options={SHRINK_LEVELS.map((l) => ({ value: l.value, label: l.label }))}
        onChange={onChange}
      />
      <span className="muted small">{SHRINK_LEVELS.find((l) => l.value === value)?.hint}</span>
    </>
  );
}
