import { Button } from "@ecomminux/admin";

interface Props {
  filter: { name?: string };
  change: (part: { name?: string }) => void;
}

export default function OnlyMugs({ filter, change }: Props) {
  const isOn = filter.name === "Mug";
  return (
    <Button aria-pressed={isOn} onClick={() => change({ name: isOn ? "" : "Mug" })}>
      Only mugs
    </Button>
  );
}
