import { Button, Dialog, type ExampleProduct } from "@ecomminux/admin";
import { useState } from "react";

export default function MakeCard({ record }: { record: ExampleProduct }) {
  const [isOpen, setOpen] = useState(false);
  return (
    <>
      <Button onClick={() => setOpen(true)}>Make a gift card</Button>
      {isOpen ? (
        <Dialog title={`A gift card for ${record.name}?`} close={() => setOpen(false)}>
          <Button onClick={() => setOpen(false)}>Not now</Button>
        </Dialog>
      ) : null}
    </>
  );
}
