import { Title } from "@ecomminux/admin";
import { Link, useNavigate } from "@tanstack/react-router";
import { MarketForm } from "./form.tsx";
import { texts } from "./texts.ts";

export default function NewMarketPage() {
  const navigate = useNavigate();
  return (
    <>
      <Title>{texts.add}</Title>
      <MarketForm done={(id) => void navigate({ to: "/catalog/markets/$id", params: { id } })} />
      <p>
        <Link to="/catalog/markets">{texts.back}</Link>
      </p>
    </>
  );
}
