export function StepHeading({ title, body, id }: { title: string; body?: string; id?: string }) {
  return (
    <div className="mb-6">
      <h2 id={id} className="text-2xl font-semibold tracking-tight text-balance">
        {title}
      </h2>
      {body && <p className="mt-1.5 text-muted-foreground text-pretty">{body}</p>}
    </div>
  );
}
