import { Button } from "@ecomminux/admin";

export default function OnlyMugs({ change }: { change: (part: { find?: string }) => void }) {
  return <Button onClick={() => change({ find: "mug" })}>Only mugs</Button>;
}
