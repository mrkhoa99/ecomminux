import { choose } from "@ecomminux/admin";

export const texts = choose({
  en: {
    title: "Payment",
    free: "It costs nothing.",
    state: "State",
    states: {
      new: "Not sent yet",
      sent: "Waiting for the answer",
      waiting: "Waiting for the buyer",
      to_collect: "The buyer pays at the door",
      received: "Received",
      approved: "Approved",
      declined: "Declined",
    } as Record<string, string>,
    method: "Method",
    amount: "Amount",
    changed: "Last change",
    test: "This was a test, without real money.",
  },
});
