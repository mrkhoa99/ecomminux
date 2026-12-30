import { Button } from "@ecomminux/admin";
import { useState } from "react";

export default function MakeCard({ record }: { record: { name: string } }) {
  const [isMade, setMade] = useState(false);
  return isMade ? <span role="status">A card for {record.name}</span> : <Button onClick={() => setMade(true)}>Make a gift card</Button>;
}
